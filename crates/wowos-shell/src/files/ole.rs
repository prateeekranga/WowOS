//! The line to Windows Search: its service, and the OLE DB provider that answers queries.
//!
//! Everything here is unsafe plumbing, kept apart from the logic in the parent module so that
//! the rest of the file reads without it. The `windows` crate has these interfaces, but only
//! behind its `Win32_System_Search` feature, and switching that on makes the whole crate compile
//! again, which this machine cannot afford. So the seven interfaces that a query needs are declared
//! here with `windows_core::interface`. Slot order and signatures follow the Windows SDK headers
//! (`oledb.h`, `msdasc.h`); the tests below pin the interface ids, the position of every slot that
//! is called and the layout of the binding structure, because a wrong layout would corrupt
//! memory instead of failing. A wrong interface id fails at once, when the provider is asked
//! for the interface.
//!
//! The slots of an interface are declared in the order of the header, up to the last one that is
//! called. Two interfaces are declared to the end of their table in the header, past their last
//! call: `IDBInitialize` (`Uninitialize`) and `IRowset` (`RestartPosition`); neither is called.
//! The slots before a called one that this module never calls (`Cancel`, `GetBindings` and so on)
//! are there to keep the numbering right.
//!
//! What the provider hands over is read with care, because it is memory this program does not
//! own: a name or a path is read at most [`MAX_TEXT_UNITS`] units far, and a row whose text is not
//! valid UTF-16 is skipped, never converted with replacement characters.

use std::ffi::c_void;
use std::mem::{offset_of, size_of};
use std::ptr::{null, null_mut};

use windows::Win32::Foundation::E_FAIL;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::core::{Error, GUID, HRESULT, IUnknown, Interface, PCWSTR};

use self::interfaces::{DbBinding, IAccessor, ICommandText, IDBCreateCommand, IDBCreateSession, IDBInitialize, IDataInitialize, IRowset};
use super::reader::{Limits, Read, RowSource, read};
use super::{RawHit, SearchError, filetime_to_unix};
use crate::util::wide;

/// The interfaces, as the headers declare them.
mod interfaces {
    // The macro writes calls through function tables inside `unsafe fn`s without a block of
    // their own, and PascalCase method names; both are what Windows' own names look like.
    #![allow(non_snake_case, dead_code, unsafe_op_in_unsafe_fn, missing_docs)]

    use std::ffi::c_void;

    use windows_core::{GUID, IUnknown, IUnknown_Vtbl, PCWSTR, PWSTR, Result, interface};

    /// `DBBINDING` of `oledb.h`: how one column of a row is handed over. Pointers and offsets are
    /// pointer-sized, which is the 64-bit layout. (On 32-bit Windows the header packs the structure
    /// to two bytes.)
    #[repr(C)]
    #[cfg_attr(target_arch = "x86", repr(packed(2)))]
    #[derive(Clone, Copy)]
    pub struct DbBinding {
        /// Which column, counting from 1 in the order of the `SELECT`.
        pub ordinal: usize,
        /// Where in the row buffer the value goes.
        pub value_offset: usize,
        pub length_offset: usize,
        /// Where the status of the value goes.
        pub status_offset: usize,
        pub type_info: *mut c_void,
        pub object: *mut c_void,
        pub bind_ext: *mut c_void,
        /// Which of value, length and status are wanted (`DBPART_*`).
        pub part: u32,
        /// Who owns memory the provider hands over (`DBMEMOWNER_*`).
        pub mem_owner: u32,
        pub param_io: u32,
        pub max_len: usize,
        pub flags: u32,
        /// The type the value is handed over as (`DBTYPE_*`).
        pub kind: u16,
        pub precision: u8,
        pub scale: u8,
    }

    /// `IDataInitialize`, `msdasc.h`: makes a data source from a connection string.
    #[interface("2206ccb1-19c1-11d1-89e0-00c04fd7a829")]
    pub unsafe trait IDataInitialize: IUnknown {
        pub fn GetDataSource(
            &self,
            punkouter: *mut c_void,
            dwclsctx: u32,
            pwszinitializationstring: PCWSTR,
            riid: *const GUID,
            ppdatasource: *mut Option<IUnknown>,
        ) -> Result<()>;
    }

    /// `IDBInitialize`, `oledb.h`.
    #[interface("0c733a8b-2a1c-11ce-ade5-00aa0044773d")]
    pub unsafe trait IDBInitialize: IUnknown {
        pub fn Initialize(&self) -> Result<()>;
        pub fn Uninitialize(&self) -> Result<()>;
    }

    /// `IDBCreateSession`, `oledb.h`.
    #[interface("0c733a5d-2a1c-11ce-ade5-00aa0044773d")]
    pub unsafe trait IDBCreateSession: IUnknown {
        pub fn CreateSession(&self, punkouter: *mut c_void, riid: *const GUID, ppdbsession: *mut Option<IUnknown>) -> Result<()>;
    }

    /// `IDBCreateCommand`, `oledb.h`.
    #[interface("0c733a1d-2a1c-11ce-ade5-00aa0044773d")]
    pub unsafe trait IDBCreateCommand: IUnknown {
        pub fn CreateCommand(&self, punkouter: *mut c_void, riid: *const GUID, ppcommand: *mut Option<IUnknown>) -> Result<()>;
    }

    /// `ICommandText`, `oledb.h`. In the header it inherits from `ICommand`; the three slots of
    /// that come first here, which is the same table.
    #[interface("0c733a27-2a1c-11ce-ade5-00aa0044773d")]
    pub unsafe trait ICommandText: IUnknown {
        // ICommand
        pub fn Cancel(&self) -> Result<()>;
        pub fn Execute(
            &self,
            punkouter: *mut c_void,
            riid: *const GUID,
            pparams: *mut c_void,
            pcrowsaffected: *mut isize,
            pprowset: *mut Option<IUnknown>,
        ) -> Result<()>;
        pub fn GetDBSession(&self, riid: *const GUID, ppsession: *mut Option<IUnknown>) -> Result<()>;
        // ICommandText
        pub fn GetCommandText(&self, pguiddialect: *mut GUID, ppwszcommand: *mut PWSTR) -> Result<()>;
        pub fn SetCommandText(&self, rguiddialect: *const GUID, pwszcommand: PCWSTR) -> Result<()>;
    }

    /// `IRowset`, `oledb.h`. A row handle (`HROW`) and an accessor handle (`HACCESSOR`) are both
    /// pointer-sized integers.
    #[interface("0c733a7c-2a1c-11ce-ade5-00aa0044773d")]
    pub unsafe trait IRowset: IUnknown {
        pub fn AddRefRows(&self, crows: usize, rghrows: *const usize, rgrefcounts: *mut u32, rgrowstatus: *mut u32) -> Result<()>;
        pub fn GetData(&self, hrow: usize, haccessor: usize, pdata: *mut c_void) -> Result<()>;
        pub fn GetNextRows(&self, hreserved: usize, lrowsoffset: isize, crows: isize, pcrowsobtained: *mut usize, prghrows: *mut *mut usize) -> Result<()>;
        pub fn ReleaseRows(&self, crows: usize, rghrows: *const usize, rgrowoptions: *const u32, rgrefcounts: *mut u32, rgrowstatus: *mut u32) -> Result<()>;
        pub fn RestartPosition(&self, hreserved: usize) -> Result<()>;
    }

    /// `IAccessor`, `oledb.h`.
    #[interface("0c733a8c-2a1c-11ce-ade5-00aa0044773d")]
    pub unsafe trait IAccessor: IUnknown {
        pub fn AddRefAccessor(&self, haccessor: usize, pcrefcount: *mut u32) -> Result<()>;
        pub fn CreateAccessor(
            &self,
            dwaccessorflags: u32,
            cbindings: usize,
            rgbindings: *const DbBinding,
            cbrowsize: usize,
            phaccessor: *mut usize,
            rgstatus: *mut u32,
        ) -> Result<()>;
        pub fn GetBindings(&self, haccessor: usize, pdwaccessorflags: *mut u32, pcbindings: *mut usize, prgbindings: *mut *mut DbBinding) -> Result<()>;
        pub fn ReleaseAccessor(&self, haccessor: usize, pcrefcount: *mut u32) -> Result<()>;
    }
}

// Constants from oledb.h --------------------------------------------------------------------------

/// The class of the OLE DB service components, which turn a connection string into a data source.
const MSDAINITIALIZE: GUID = GUID::from_u128(0x2206cdb0_19c1_11d1_89e0_00c04fd7a829);
/// The "default" command language, which the Windows Search provider reads as its own SQL.
const DBGUID_DEFAULT: GUID = GUID::from_u128(0xc8b521fb_5cf3_11ce_ade5_00aa0044773d);
/// `DBACCESSOR_ROWDATA`: an accessor for the data of a row.
const DBACCESSOR_ROWDATA: u32 = 0x2;
/// `DBPART_VALUE | DBPART_STATUS`: hand over the value and say whether it is there.
const DBPART_VALUE_AND_STATUS: u32 = 0x1 | 0x4;
/// `DBMEMOWNER_CLIENTOWNED`: the value is copied into the row.
const DBMEMOWNER_CLIENTOWNED: u32 = 0;
/// `DBMEMOWNER_PROVIDEROWNED`: the provider keeps memory it hands over, until the row is released.
const DBMEMOWNER_PROVIDEROWNED: u32 = 0x1;
/// `DBPARAMIO_NOTPARAM`: the column is not a parameter.
const DBPARAMIO_NOTPARAM: u32 = 0;
/// `DBTYPE_WSTR | DBTYPE_BYREF`: zero-terminated UTF-16 text, handed over as a pointer.
const DBTYPE_TEXT_BY_REFERENCE: u16 = 130 | 0x4000;
const DBTYPE_UI4: u16 = 19;
const DBTYPE_FILETIME: u16 = 64;
/// `DBSTATUS_S_OK`: the value is there.
const DBSTATUS_S_OK: u32 = 0;
/// `DB_E_ALREADYINITIALIZED`.
const DB_E_ALREADYINITIALIZED: HRESULT = HRESULT(0x8004_0E52_u32 as i32);

/// Rows read from the index per call.
const BATCH: usize = 32;

// The service --------------------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ServiceState {
    Running,
    Starting,
    Stopped,
    Missing,
    /// The service manager would not say. Not a reason to give up: the index may still answer.
    Unknown,
}

/// `SERVICE_STATUS` of `winsvc.h`.
#[repr(C)]
#[derive(Default)]
struct ServiceStatus {
    service_type: u32,
    current_state: u32,
    controls_accepted: u32,
    exit_code: u32,
    service_exit_code: u32,
    check_point: u32,
    wait_hint: u32,
}

// The service manager. Declared here because the `windows` feature for it is not switched on.
#[link(name = "advapi32")]
unsafe extern "system" {
    fn OpenSCManagerW(machine_name: *const u16, database_name: *const u16, desired_access: u32) -> *mut c_void;
    fn OpenServiceW(manager: *mut c_void, service_name: *const u16, desired_access: u32) -> *mut c_void;
    fn QueryServiceStatus(service: *mut c_void, status: *mut ServiceStatus) -> i32;
    fn CloseServiceHandle(handle: *mut c_void) -> i32;
}

const SC_MANAGER_CONNECT: u32 = 0x1;
const SERVICE_QUERY_STATUS: u32 = 0x4;
const ERROR_SERVICE_DOES_NOT_EXIST: i32 = 1060;

/// Closes a service-manager handle when dropped.
struct ServiceHandle(*mut c_void);

impl Drop for ServiceHandle {
    fn drop(&mut self) {
        // SAFETY: the handle was opened by this program and is closed only here.
        let _ = unsafe { CloseServiceHandle(self.0) };
    }
}

/// Reads the state of the Windows Search service from the service manager. This only looks; it
/// never starts, stops or changes the service.
pub(super) fn search_service_state() -> ServiceState {
    let name = wide("WSearch");
    // SAFETY: plain calls with a zero-terminated name that outlives them; every handle opened is
    // wrapped at once in a guard that closes it.
    unsafe {
        let manager = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if manager.is_null() {
            return ServiceState::Unknown;
        }
        let manager = ServiceHandle(manager);
        let service = OpenServiceW(manager.0, name.as_ptr(), SERVICE_QUERY_STATUS);
        if service.is_null() {
            let missing = std::io::Error::last_os_error().raw_os_error() == Some(ERROR_SERVICE_DOES_NOT_EXIST);
            return if missing { ServiceState::Missing } else { ServiceState::Unknown };
        }
        let service = ServiceHandle(service);
        let mut status = ServiceStatus::default();
        if QueryServiceStatus(service.0, &mut status) == 0 {
            return ServiceState::Unknown;
        }
        classify_service(status.current_state)
    }
}

/// Reads a service's reported state (`dwCurrentState`).
pub(super) fn classify_service(state: u32) -> ServiceState {
    match state {
        4 | 6 => ServiceState::Running,
        2 | 5 => ServiceState::Starting,
        1 | 3 | 7 => ServiceState::Stopped,
        _ => ServiceState::Unknown,
    }
}

/// The sentence for the person when the index cannot be asked, given what the service says.
pub(super) fn unavailable(state: ServiceState) -> Option<&'static str> {
    match state {
        ServiceState::Stopped => Some("Windows Search is turned off, so files can't be searched."),
        ServiceState::Starting => Some("Windows Search is still starting. Try again in a moment."),
        ServiceState::Missing => Some("Windows Search isn't installed on this computer."),
        ServiceState::Running | ServiceState::Unknown => None,
    }
}

/// Tags a failure with the step that failed, so that a report says where as well as what.
fn at(step: &'static str) -> impl Fn(Error) -> Error {
    move |error| Error::new(error.code(), step)
}

/// What the program was doing when Windows failed it, which decides what kind of error the caller gets.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Phase {
    /// Making the connection: the index could not be reached.
    Connecting,
    /// A connection that was made, asked a question: the index was asked and failed.
    Asking,
}

/// Writes a failure of Windows to the log: the step that failed and the code, and nothing else.
///
/// `error.message()` is the fixed text `at` gave the error, never text from the provider, which
/// replaces the provider's own error object (that one may quote the statement). This is the one
/// place failures are logged, and what is logged here is all that may be: never the statement, the
/// words searched for, a name or a path.
pub(super) fn log_failure(error: &Error) {
    log::warn!("file search: Windows failed the step \"{}\" with {:#010x}", error.message(), error.code().0 as u32);
}

/// The error for a failure while talking to the index, in a plain sentence for the person: what
/// the service manager says when the service is not running, and otherwise that the index did not
/// answer. The step and the code are not in the sentence; they go to the log, see [`log_failure`].
pub(super) fn explain(error: &Error, phase: Phase) -> SearchError {
    explain_with(search_service_state(), error, phase)
}

fn explain_with(state: ServiceState, error: &Error, phase: Phase) -> SearchError {
    if let Some(reason) = unavailable(state) {
        // Nothing wrong with the program: the service is off, so the person is told so. Not a
        // warning, since a search with the service off fails like this on every keystroke.
        log::debug!("file search: the service is {state:?}; the step \"{}\" failed with {:#010x}", error.message(), error.code().0 as u32);
        return SearchError::Unavailable(reason.to_string());
    }
    log_failure(error);
    let sentence = "Windows Search did not answer.".to_string();
    match phase {
        Phase::Connecting => SearchError::Unavailable(sentence),
        Phase::Asking => SearchError::Failed(sentence),
    }
}

// The connection -----------------------------------------------------------------------------------

/// A connection to the index. Only ever used on the thread that made it.
pub(super) struct Connection {
    /// Makes a command for each search.
    commands: IDBCreateCommand,
    /// The data source the session came from. Declared after the session so it goes last.
    _source: IDBInitialize,
}

/// The four columns of a row, as the accessor lays them out. Each value has a status beside it;
/// only a status of `DBSTATUS_S_OK` means the value is there.
#[repr(C)]
struct RowBuf {
    name_status: u32,
    name: *const u16,
    path_status: u32,
    path: *const u16,
    attributes_status: u32,
    attributes: u32,
    modified_status: u32,
    modified: u64,
}

impl RowBuf {
    fn empty() -> Self {
        Self {
            name_status: 0,
            name: null(),
            path_status: 0,
            path: null(),
            attributes_status: 0,
            attributes: 0,
            modified_status: 0,
            modified: 0,
        }
    }
}

impl Connection {
    /// Connects. A failure says in plain words what is wrong, and is `Unavailable`: the index
    /// could not be reached.
    pub(super) fn open() -> Result<Self, SearchError> {
        let state = search_service_state();
        if let Some(reason) = unavailable(state) {
            log::debug!("file search: not connecting, the service is {state:?}");
            return Err(SearchError::Unavailable(reason.to_string()));
        }
        // SAFETY: COM is initialised on this thread (the worker does it before anything else).
        unsafe { Self::connect() }.map_err(|error| explain(&error, Phase::Connecting))
    }

    /// # Safety
    /// COM must be initialised on the calling thread.
    unsafe fn connect() -> Result<Self, Error> {
        // The catalog that Windows itself searches.
        let connection_string = wide("Provider=Search.CollatorDSO;Extended Properties='Application=Windows';");
        // SAFETY: as stated above; every pointer passed is to a live local or is null where the
        // interface allows it, and every interface is released when its wrapper drops.
        unsafe {
            let initializer = CoCreateInstance::<_, IDataInitialize>(&MSDAINITIALIZE, None, CLSCTX_INPROC_SERVER).map_err(at("service components"))?;
            let mut made: Option<IUnknown> = None;
            initializer
                .GetDataSource(null_mut(), CLSCTX_INPROC_SERVER.0, PCWSTR(connection_string.as_ptr()), &IDBInitialize::IID, &mut made)
                .map_err(at("data source"))?;
            let source: IDBInitialize = made.ok_or_else(|| Error::from(E_FAIL)).and_then(|unknown| unknown.cast()).map_err(at("data source interface"))?;
            // The data source comes back initialised from its connection string. Initialising
            // twice is reported as "already initialised", which is the state wanted.
            if let Err(e) = source.Initialize() {
                if e.code() != DB_E_ALREADYINITIALIZED {
                    return Err(at("initialise")(e));
                }
            }
            let sessions: IDBCreateSession = source.cast().map_err(at("session factory"))?;
            let mut session: Option<IUnknown> = None;
            sessions.CreateSession(null_mut(), &IDBCreateCommand::IID, &mut session).map_err(at("session"))?;
            let commands: IDBCreateCommand = session.ok_or_else(|| Error::from(E_FAIL)).and_then(|unknown| unknown.cast()).map_err(at("command factory"))?;
            Ok(Self { commands, _source: source })
        }
    }

    /// Runs one statement and reads its rows with [`read`]: the ones nobody means are set aside
    /// as they come, and the answer says how the reading ended (see [`ReadEnd`](super::reader::ReadEnd)).
    ///
    /// The index returns rows in the order of its own tables, which tends to keep a folder's files
    /// together, so one big tool folder can fill the first thousand rows. Reading on until enough
    /// good rows are in hand gets past it at a few microseconds a row.
    pub(super) fn query(&self, sql: &str, limits: &Limits, stop: &dyn Fn() -> bool) -> Result<Read, Error> {
        let sql = wide(sql);
        // SAFETY: COM calls on this thread; `sql` outlives the calls that read it, and the rowset
        // is read and released inside `RowsetSource` and its guards.
        unsafe {
            let mut made: Option<IUnknown> = None;
            self.commands.CreateCommand(null_mut(), &ICommandText::IID, &mut made).map_err(at("command"))?;
            let command: ICommandText = made.ok_or_else(|| Error::from(E_FAIL)).and_then(|unknown| unknown.cast()).map_err(at("command text"))?;
            command.SetCommandText(&DBGUID_DEFAULT, PCWSTR(sql.as_ptr())).map_err(at("statement"))?;
            let mut rowset_made: Option<IUnknown> = None;
            command.Execute(null_mut(), &IRowset::IID, null_mut(), null_mut(), &mut rowset_made).map_err(at("query"))?;
            let rowset: IRowset = rowset_made.ok_or_else(|| Error::from(E_FAIL)).and_then(|unknown| unknown.cast()).map_err(at("rowset"))?;
            // SAFETY: the statement selects the four columns in the order `bindings` describes.
            let mut source = RowsetSource::new(&rowset)?;
            read(&mut source, limits, stop)
        }
    }
}

/// Describes where each column of a row goes in a [`RowBuf`] and how to hand it over.
fn bindings() -> [DbBinding; 4] {
    let column = |ordinal: usize, value_offset: usize, status_offset: usize, kind: u16, mem_owner: u32| DbBinding {
        ordinal,
        value_offset,
        length_offset: 0,
        status_offset,
        type_info: null_mut(),
        object: null_mut(),
        bind_ext: null_mut(),
        part: DBPART_VALUE_AND_STATUS,
        mem_owner,
        param_io: DBPARAMIO_NOTPARAM,
        max_len: 0,
        flags: 0,
        kind,
        precision: 0,
        scale: 0,
    };
    // For text, the provider keeps the string and the row holds a pointer to it, good until the
    // row is released: nothing to size or free. Only pointer types may be provider-owned; the
    // numbers are copied into the row.
    [
        column(1, offset_of!(RowBuf, name), offset_of!(RowBuf, name_status), DBTYPE_TEXT_BY_REFERENCE, DBMEMOWNER_PROVIDEROWNED),
        column(2, offset_of!(RowBuf, path), offset_of!(RowBuf, path_status), DBTYPE_TEXT_BY_REFERENCE, DBMEMOWNER_PROVIDEROWNED),
        column(3, offset_of!(RowBuf, attributes), offset_of!(RowBuf, attributes_status), DBTYPE_UI4, DBMEMOWNER_CLIENTOWNED),
        column(4, offset_of!(RowBuf, modified), offset_of!(RowBuf, modified_status), DBTYPE_FILETIME, DBMEMOWNER_CLIENTOWNED),
    ]
}

/// An accessor on a rowset, released when dropped.
struct Accessor {
    interface: IAccessor,
    handle: usize,
}

impl Accessor {
    /// # Safety
    /// `rowset` must be a live rowset of a statement that selects the four columns in the order of [`bindings`].
    unsafe fn create(rowset: &IRowset) -> Result<Self, Error> {
        let interface: IAccessor = rowset.cast().map_err(at("accessor interface"))?;
        let bindings = bindings();
        let mut handle = 0usize;
        let mut statuses = [0u32; 4];
        // SAFETY: `bindings`, `statuses` (one entry per binding) and `handle` are live locals; the
        // offsets describe `RowBuf`, whose size is given as the row size.
        let created = unsafe {
            interface.CreateAccessor(DBACCESSOR_ROWDATA, bindings.len(), bindings.as_ptr(), size_of::<RowBuf>(), &mut handle, statuses.as_mut_ptr())
        };
        // On failure the provider says which binding it did not like, one status for each.
        created.map_err(|error| Error::new(error.code(), format!("accessor, binding statuses {statuses:?}")))?;
        Ok(Self { interface, handle })
    }
}

impl Drop for Accessor {
    fn drop(&mut self) {
        // SAFETY: the handle came from `CreateAccessor` on this interface and is released only here.
        let _ = unsafe { self.interface.ReleaseAccessor(self.handle, null_mut()) };
    }
}

/// Row handles obtained from the provider, released when dropped, whatever happens in between.
struct HeldRows<'a> {
    rowset: &'a IRowset,
    rows: [usize; BATCH],
    count: usize,
}

impl Drop for HeldRows<'_> {
    fn drop(&mut self) {
        if self.count > 0 {
            // SAFETY: the first `count` entries are row handles the provider gave out and has not
            // had back yet.
            let _ = unsafe { self.rowset.ReleaseRows(self.count, self.rows.as_ptr(), null(), null_mut(), null_mut()) };
        }
    }
}

/// The rows of one rowset, a batch at a time, for [`read`].
struct RowsetSource<'a> {
    rowset: &'a IRowset,
    accessor: Accessor,
}

impl<'a> RowsetSource<'a> {
    /// # Safety
    /// `rowset` must be a live rowset of a statement selecting the four columns in the order of [`bindings`].
    unsafe fn new(rowset: &'a IRowset) -> Result<Self, Error> {
        // SAFETY: as stated.
        let accessor = unsafe { Accessor::create(rowset)? };
        Ok(Self { rowset, accessor })
    }
}

impl RowSource for RowsetSource<'_> {
    fn next_batch(&mut self) -> Result<Vec<Option<RawHit>>, Error> {
        // SAFETY: `new` was given a rowset of the statement `bindings` describes, which is still
        // alive (this borrows it). Every batch of rows is released by its guard on every path out,
        // including `?`, and the text of a row is copied before that.
        unsafe {
            let mut held = HeldRows { rowset: self.rowset, rows: [0; BATCH], count: 0 };
            let mut obtained = 0usize;
            // The provider writes the row handles to the array this points at.
            let mut rows_out = held.rows.as_mut_ptr();
            let fetched = self.rowset.GetNextRows(0, 0, BATCH as isize, &mut obtained, &mut rows_out);
            // The guard owns the rows the provider says it wrote, even if it also reports a failure
            // (it should not: a failed call obtains none). `obtained` starts at 0 and the array is
            // zeroed, so a provider that writes nothing leaves nothing to release. Only then `?`.
            held.count = obtained.min(BATCH);
            fetched.map_err(at("fetch"))?;
            let mut batch = Vec::with_capacity(held.count);
            let mut unreadable = 0usize;
            let mut first_error: Option<Error> = None;
            for &handle in held.rows.iter().take(held.count) {
                let mut row = RowBuf::empty();
                match self.rowset.GetData(handle, self.accessor.handle, &mut row as *mut RowBuf as *mut c_void) {
                    Ok(()) => batch.push(raw_hit(&row)),
                    // A row the provider will not give up is one row lost: the row buffer is not
                    // looked at, and the rows read before and after it are not thrown away with it.
                    Err(error) => {
                        unreadable += 1;
                        first_error.get_or_insert_with(|| at("read row")(error));
                        batch.push(None);
                    }
                }
            }
            if let Some(error) = first_error {
                // A rowset or a connection that is gone fails for every row, and must reach the
                // caller as a failure (the ladder of the worker); a few rows that fail do not.
                if unreadable == batch.len() {
                    return Err(error);
                }
                log::debug!("file search: {unreadable} of {} rows could not be read (first failure {:#010x})", batch.len(), error.code().0 as u32);
            }
            Ok(batch)
        }
    }
}

/// The longest name or path read, in UTF-16 units. NTFS allows 32 767 units; nothing ordinary comes
/// near 4096, and a longer one makes the row be skipped rather than held in memory.
const MAX_TEXT_UNITS: usize = 4096;

/// Copies a zero-terminated UTF-16 string. `None` for a null pointer, for text longer than
/// [`MAX_TEXT_UNITS`] and for text that is not valid UTF-16 (a lone surrogate, which NTFS allows
/// in a name): a path with a replacement character in it names no file, so such a row is skipped.
///
/// The units are read one at a time with `read_unaligned`, and no slice is made over memory that
/// is not this program's: a slice (or a plain read) of a `u16` assumes an even address, and a
/// provider that handed over an odd one would make a build with debug checks stop the program.
///
/// # Safety
/// `pointer` must be null or point to a zero-terminated string that is readable up to and
/// including its terminator, or up to [`MAX_TEXT_UNITS`] + 1 units, whichever comes first.
unsafe fn read_text(pointer: *const u16) -> Option<String> {
    if pointer.is_null() {
        return None;
    }
    // SAFETY: by the contract, every unit up to the terminator is readable, and the callers below
    // read no further than one unit past the longest text allowed.
    let unit = |index: usize| -> u16 { unsafe { pointer.add(index).read_unaligned() } };
    let mut length = 0usize;
    while unit(length) != 0 {
        length += 1;
        if length > MAX_TEXT_UNITS {
            return None;
        }
    }
    // The `length` units before the terminator were just read once already.
    char::decode_utf16((0..length).map(unit)).collect::<Result<String, _>>().ok()
}

/// Turns what the accessor filled in into a [`RawHit`]. A row without a name or a path, or with
/// one that cannot be read as text, is dropped (`None`).
///
/// # Safety
/// The text pointers in `row` must be the ones the provider just handed out for a row that has
/// not been released, or null.
unsafe fn raw_hit(row: &RowBuf) -> Option<RawHit> {
    let text = |status: u32, pointer: *const u16| {
        if status != DBSTATUS_S_OK {
            return None;
        }
        // SAFETY: a zero-terminated string owned by the provider until the row is released.
        unsafe { read_text(pointer) }.filter(|text| !text.is_empty())
    };
    Some(RawHit {
        name: text(row.name_status, row.name)?,
        path: text(row.path_status, row.path)?,
        attributes: if row.attributes_status == DBSTATUS_S_OK { row.attributes } else { 0 },
        modified: if row.modified_status == DBSTATUS_S_OK { filetime_to_unix(row.modified) } else { None },
    })
}

#[cfg(test)]
mod tests {
    use super::interfaces::{IAccessor_Vtbl, ICommandText_Vtbl, IDBCreateCommand_Vtbl, IDBCreateSession_Vtbl, IDBInitialize_Vtbl, IDataInitialize_Vtbl, IRowset_Vtbl};
    use super::*;

    /// A wrong id makes asking the provider for the interface fail, but pinning them also stops
    /// an accidental edit.
    #[test]
    fn interface_ids_are_the_published_ones() {
        assert_eq!(IDataInitialize::IID, GUID::from_u128(0x2206ccb1_19c1_11d1_89e0_00c04fd7a829));
        assert_eq!(IDBInitialize::IID, GUID::from_u128(0x0c733a8b_2a1c_11ce_ade5_00aa0044773d));
        assert_eq!(IDBCreateSession::IID, GUID::from_u128(0x0c733a5d_2a1c_11ce_ade5_00aa0044773d));
        assert_eq!(IDBCreateCommand::IID, GUID::from_u128(0x0c733a1d_2a1c_11ce_ade5_00aa0044773d));
        assert_eq!(ICommandText::IID, GUID::from_u128(0x0c733a27_2a1c_11ce_ade5_00aa0044773d));
        assert_eq!(IRowset::IID, GUID::from_u128(0x0c733a7c_2a1c_11ce_ade5_00aa0044773d));
        assert_eq!(IAccessor::IID, GUID::from_u128(0x0c733a8c_2a1c_11ce_ade5_00aa0044773d));
        assert_eq!(MSDAINITIALIZE, GUID::from_u128(0x2206cdb0_19c1_11d1_89e0_00c04fd7a829));
        assert_eq!(DBGUID_DEFAULT, GUID::from_u128(0xc8b521fb_5cf3_11ce_ade5_00aa0044773d));
    }

    /// The position of each slot that is called, counted in pointers from the start of the table,
    /// where the three slots of `IUnknown` come first. The order is that of the SDK headers.
    #[test]
    fn slots_are_where_the_headers_put_them() {
        let slot = |offset: usize| offset / size_of::<usize>();
        assert_eq!(slot(offset_of!(IDataInitialize_Vtbl, GetDataSource)), 3);
        assert_eq!(slot(offset_of!(IDBInitialize_Vtbl, Initialize)), 3);
        assert_eq!(slot(offset_of!(IDBInitialize_Vtbl, Uninitialize)), 4);
        assert_eq!(slot(offset_of!(IDBCreateSession_Vtbl, CreateSession)), 3);
        assert_eq!(slot(offset_of!(IDBCreateCommand_Vtbl, CreateCommand)), 3);
        // ICommand: Cancel, Execute, GetDBSession. Then ICommandText: GetCommandText, SetCommandText.
        assert_eq!(slot(offset_of!(ICommandText_Vtbl, Cancel)), 3);
        assert_eq!(slot(offset_of!(ICommandText_Vtbl, Execute)), 4);
        assert_eq!(slot(offset_of!(ICommandText_Vtbl, GetDBSession)), 5);
        assert_eq!(slot(offset_of!(ICommandText_Vtbl, GetCommandText)), 6);
        assert_eq!(slot(offset_of!(ICommandText_Vtbl, SetCommandText)), 7);
        assert_eq!(slot(offset_of!(IRowset_Vtbl, AddRefRows)), 3);
        assert_eq!(slot(offset_of!(IRowset_Vtbl, GetData)), 4);
        assert_eq!(slot(offset_of!(IRowset_Vtbl, GetNextRows)), 5);
        assert_eq!(slot(offset_of!(IRowset_Vtbl, ReleaseRows)), 6);
        assert_eq!(slot(offset_of!(IRowset_Vtbl, RestartPosition)), 7);
        assert_eq!(slot(offset_of!(IAccessor_Vtbl, AddRefAccessor)), 3);
        assert_eq!(slot(offset_of!(IAccessor_Vtbl, CreateAccessor)), 4);
        assert_eq!(slot(offset_of!(IAccessor_Vtbl, GetBindings)), 5);
        assert_eq!(slot(offset_of!(IAccessor_Vtbl, ReleaseAccessor)), 6);
    }

    /// `DBBINDING` as `oledb.h` lays it out for 64-bit Windows: seven pointer-sized fields, three
    /// 32-bit fields, one pointer-sized, one 32-bit, one 16-bit and two bytes.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn binding_layout_is_that_of_the_header() {
        assert_eq!(size_of::<DbBinding>(), 88);
        assert_eq!(offset_of!(DbBinding, ordinal), 0);
        assert_eq!(offset_of!(DbBinding, value_offset), 8);
        assert_eq!(offset_of!(DbBinding, length_offset), 16);
        assert_eq!(offset_of!(DbBinding, status_offset), 24);
        assert_eq!(offset_of!(DbBinding, type_info), 32);
        assert_eq!(offset_of!(DbBinding, object), 40);
        assert_eq!(offset_of!(DbBinding, bind_ext), 48);
        assert_eq!(offset_of!(DbBinding, part), 56);
        assert_eq!(offset_of!(DbBinding, mem_owner), 60);
        assert_eq!(offset_of!(DbBinding, param_io), 64);
        assert_eq!(offset_of!(DbBinding, max_len), 72);
        assert_eq!(offset_of!(DbBinding, flags), 80);
        assert_eq!(offset_of!(DbBinding, kind), 84);
        assert_eq!(offset_of!(DbBinding, precision), 86);
        assert_eq!(offset_of!(DbBinding, scale), 87);
    }

    #[test]
    fn the_constants_are_those_of_the_header() {
        assert_eq!(DBACCESSOR_ROWDATA, 2);
        assert_eq!(DBPART_VALUE_AND_STATUS, 5);
        assert_eq!(DBMEMOWNER_CLIENTOWNED, 0);
        assert_eq!(DBMEMOWNER_PROVIDEROWNED, 1);
        assert_eq!(DBPARAMIO_NOTPARAM, 0);
        assert_eq!(DBTYPE_TEXT_BY_REFERENCE, 0x4082);
        assert_eq!(DBTYPE_UI4, 19);
        assert_eq!(DBTYPE_FILETIME, 64);
        assert_eq!(DBSTATUS_S_OK, 0);
        assert_eq!(DB_E_ALREADYINITIALIZED.0 as u32, 0x8004_0E52);
    }

    /// The row buffer as the bindings describe it, with the numbers written out by hand (they are
    /// the 64-bit layout of `repr(C)`: a 32-bit status, then a value of its own alignment). The
    /// check compares `bindings()` and `offset_of!` with these numbers and not with each other.
    #[cfg(target_pointer_width = "64")]
    #[test]
    fn the_row_buffer_is_where_the_bindings_say() {
        assert_eq!(size_of::<RowBuf>(), 56);
        assert_eq!(align_of::<RowBuf>(), 8);
        assert_eq!(offset_of!(RowBuf, name_status), 0);
        assert_eq!(offset_of!(RowBuf, name), 8);
        assert_eq!(offset_of!(RowBuf, path_status), 16);
        assert_eq!(offset_of!(RowBuf, path), 24);
        assert_eq!(offset_of!(RowBuf, attributes_status), 32);
        assert_eq!(offset_of!(RowBuf, attributes), 36);
        assert_eq!(offset_of!(RowBuf, modified_status), 40);
        assert_eq!(offset_of!(RowBuf, modified), 48);
        let columns = bindings();
        assert_eq!(columns.map(|c| c.ordinal), [1, 2, 3, 4]);
        assert_eq!(columns.map(|c| c.value_offset), [8, 24, 36, 48]);
        assert_eq!(columns.map(|c| c.status_offset), [0, 16, 32, 40]);
        assert_eq!(columns.map(|c| c.length_offset), [0, 0, 0, 0]);
        assert_eq!(columns.map(|c| c.part), [5, 5, 5, 5]);
        assert_eq!(columns.map(|c| c.kind), [0x4082, 0x4082, 19, 64]);
        // Text is the provider's to keep until the row is released; the numbers are copied into the row.
        assert_eq!(columns.map(|c| c.mem_owner), [1, 1, 0, 0]);
        // The rest of `DBBINDING` (`oledb.h`): not a parameter (DBPARAMIO_NOTPARAM, 0), no maximum
        // length (a by-reference column has none, and the numbers have a size of their own), no flags
        // (the only one, DBBINDFLAG_HTML, is 1), no precision or scale (they are for numerics), and
        // no type information, object or extension.
        assert_eq!(columns.map(|c| (c.max_len, c.flags, c.param_io, c.precision, c.scale)), [(0, 0, 0, 0, 0); 4]);
        assert!(columns.iter().all(|c| c.type_info.is_null() && c.object.is_null() && c.bind_ext.is_null()));
    }

    #[test]
    fn no_two_fields_of_the_row_overlap_and_all_fit_in_it() {
        let mut spans = [
            (offset_of!(RowBuf, name_status), 4),
            (offset_of!(RowBuf, name), size_of::<*const u16>()),
            (offset_of!(RowBuf, path_status), 4),
            (offset_of!(RowBuf, path), size_of::<*const u16>()),
            (offset_of!(RowBuf, attributes_status), 4),
            (offset_of!(RowBuf, attributes), 4),
            (offset_of!(RowBuf, modified_status), 4),
            (offset_of!(RowBuf, modified), 8),
        ];
        spans.sort_unstable();
        for pair in spans.windows(2) {
            assert!(pair[0].0 + pair[0].1 <= pair[1].0, "{pair:?}");
        }
        assert!(spans[7].0 + spans[7].1 <= size_of::<RowBuf>());
        // The values land where their types need them aligned.
        assert_eq!(offset_of!(RowBuf, name) % size_of::<usize>(), 0);
        assert_eq!(offset_of!(RowBuf, path) % size_of::<usize>(), 0);
        assert_eq!(offset_of!(RowBuf, modified) % 8, 0);
        assert_eq!(offset_of!(RowBuf, attributes) % 4, 0);
    }

    // Rows built by hand, as a provider would fill them ---------------------------------------------

    /// UTF-16 text with its terminator, the way the provider hands a string over.
    fn units(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(std::iter::once(0)).collect()
    }

    /// A row with every status "ok" for the given text and values.
    fn row_of(name: &[u16], path: &[u16]) -> RowBuf {
        RowBuf {
            name_status: DBSTATUS_S_OK,
            name: name.as_ptr(),
            path_status: DBSTATUS_S_OK,
            path: path.as_ptr(),
            attributes_status: DBSTATUS_S_OK,
            attributes: 0x20,
            modified_status: DBSTATUS_S_OK,
            // 1 January 2001 00:00:00 UTC.
            modified: 126_227_808_000_000_000,
        }
    }

    /// `DBSTATUS_S_ISNULL`: the column has no value.
    const IS_NULL: u32 = 3;

    fn convert(row: &RowBuf) -> Option<RawHit> {
        // SAFETY: every pointer in the rows of these tests is null or points to a terminated
        // buffer that outlives the call.
        unsafe { raw_hit(row) }
    }

    #[test]
    fn a_row_becomes_a_hit() {
        let (name, path) = (units("notes"), units(r"C:\Users\someone\Documents\notes.txt"));
        let hit = convert(&row_of(&name, &path)).expect("a hit");
        assert_eq!(hit.name, "notes");
        assert_eq!(hit.path, r"C:\Users\someone\Documents\notes.txt");
        assert_eq!(hit.attributes, 0x20);
        assert_eq!(hit.modified, Some(978_307_200));
    }

    #[test]
    fn a_row_without_a_name_or_a_path_is_no_hit() {
        let (name, path) = (units("notes"), units(r"C:\notes.txt"));
        let mut row = row_of(&name, &path);
        row.name = null();
        assert_eq!(convert(&row), None);
        let mut row = row_of(&name, &path);
        row.path = null();
        assert_eq!(convert(&row), None);
        // A status that says there is no value, even with a pointer in the row.
        let mut row = row_of(&name, &path);
        row.name_status = IS_NULL;
        assert_eq!(convert(&row), None);
        let mut row = row_of(&name, &path);
        row.path_status = IS_NULL;
        assert_eq!(convert(&row), None);
        // Empty text is no name.
        let empty = units("");
        assert_eq!(convert(&row_of(&empty, &path)), None);
        assert_eq!(convert(&row_of(&name, &empty)), None);
    }

    #[test]
    fn a_missing_date_or_attributes_do_not_drop_the_row() {
        let (name, path) = (units("notes"), units(r"C:\notes.txt"));
        let mut row = row_of(&name, &path);
        row.modified_status = IS_NULL;
        row.attributes_status = IS_NULL;
        let hit = convert(&row).expect("a hit");
        assert_eq!((hit.modified, hit.attributes), (None, 0));
        // A zero date, and one before 1970, are no date.
        let mut row = row_of(&name, &path);
        row.modified = 0;
        assert_eq!(convert(&row).expect("a hit").modified, None);
        row.modified = 100_000_000_000_000_000;
        assert_eq!(convert(&row).expect("a hit").modified, None);
        // A value the provider marked as not there is not read, whatever the buffer holds.
        let mut row = row_of(&name, &path);
        row.attributes = 0x2;
        row.attributes_status = 2;
        assert_eq!(convert(&row).expect("a hit").attributes, 0);
    }

    #[test]
    fn text_up_to_4096_units_is_read_and_longer_text_skips_the_row() {
        let path = units(r"C:\notes.txt");
        let at_the_limit = units(&"n".repeat(MAX_TEXT_UNITS));
        assert_eq!(convert(&row_of(&at_the_limit, &path)).map(|hit| hit.name.len()), Some(MAX_TEXT_UNITS));
        let one_too_long = units(&"n".repeat(MAX_TEXT_UNITS + 1));
        assert_eq!(convert(&row_of(&one_too_long, &path)), None);
        // The longest name NTFS allows, in a name and in a path.
        let longest = units(&"n".repeat(32_767));
        assert_eq!(convert(&row_of(&longest, &path)), None);
        assert_eq!(convert(&row_of(&units("notes"), &longest)), None);
        // Counted in UTF-16 units, not characters: 2049 characters of two units each are too long.
        let astral = units(&"\u{1F4C4}".repeat(MAX_TEXT_UNITS / 2 + 1));
        assert_eq!(convert(&row_of(&astral, &path)), None);
        let astral = units(&"\u{1F4C4}".repeat(MAX_TEXT_UNITS / 2));
        assert!(convert(&row_of(&astral, &path)).is_some());
    }

    #[test]
    fn text_at_an_odd_address_is_read_without_stopping_the_program() {
        // Bytes, with the text starting one byte in: a `u16` pointer that is not aligned.
        let text = units("notes");
        let mut bytes = vec![0u8; 1 + text.len() * 2];
        for (i, unit) in text.iter().enumerate() {
            bytes[1 + 2 * i..3 + 2 * i].copy_from_slice(&unit.to_le_bytes());
        }
        // SAFETY: the buffer holds a zero-terminated string from its second byte on.
        let pointer = unsafe { bytes.as_ptr().add(1) } as *const u16;
        assert_eq!(pointer as usize % 2, 1);
        // SAFETY: as above.
        assert_eq!(unsafe { read_text(pointer) }.as_deref(), Some("notes"));
    }

    #[test]
    fn text_that_is_not_valid_utf16_skips_the_row() {
        let path = units(r"C:\notes.txt");
        // A lone high surrogate, a lone low surrogate, and a pair in the wrong order. NTFS allows
        // them in a name; a replacement character would make a path that names no file.
        for bad in [[0x61u16, 0xD800, 0x62, 0], [0x61, 0xDC00, 0x62, 0], [0x61, 0xDC00, 0xD800, 0]] {
            assert_eq!(convert(&row_of(&bad, &path)), None, "{bad:x?}");
            assert_eq!(convert(&row_of(&units("notes"), &bad)), None, "{bad:x?}");
        }
        // A proper pair is a character.
        let pair = [0xD83Du16, 0xDCC4, 0];
        assert_eq!(convert(&row_of(&pair, &path)).expect("a hit").name, "\u{1F4C4}");
    }

    // A rowset made by hand ---------------------------------------------------------------------------

    use std::cell::{Cell, RefCell};
    use windows::core::IUnknown_Vtbl;

    /// An `IRowset` that is only a vtable pointer and some counters, the way a COM object is laid out.
    /// What it does is what the test says: how many rows `GetNextRows` reports, whether it fails, and
    /// for which row handles `GetData` fails.
    #[repr(C)]
    struct FakeRowset {
        vtable: *const IRowset_Vtbl,
        /// What `GetNextRows` writes to `pcRowsObtained`, and writes that many handles (100, 101, ...).
        obtained: usize,
        /// What `GetNextRows` returns.
        result: HRESULT,
        /// The handles `ReleaseRows` was given, in each call.
        released: RefCell<Vec<Vec<usize>>>,
        /// How many times `GetData` was called.
        reads: Cell<usize>,
        /// The row handles for which `GetData` fails.
        failing: Vec<usize>,
    }

    /// The text `GetData` hands over for a row it does not give up: "notes" and "C:\notes.txt", terminated.
    static FAKE_NAME: [u16; 6] = [110, 111, 116, 101, 115, 0];
    static FAKE_PATH: [u16; 13] = [67, 58, 92, 110, 111, 116, 101, 115, 46, 116, 120, 116, 0];

    /// An `IAccessor` of which only `ReleaseAccessor` (called when the accessor is dropped) does anything.
    #[repr(C)]
    struct FakeAccessor {
        vtable: *const IAccessor_Vtbl,
        released: Cell<Option<usize>>,
    }

    unsafe extern "system" fn no_query(_: *mut c_void, _: *const GUID, _: *mut *mut c_void) -> HRESULT {
        E_FAIL
    }
    unsafe extern "system" fn no_count(_: *mut c_void) -> u32 {
        1
    }
    unsafe extern "system" fn rowset_add_ref_rows(_: *mut c_void, _: usize, _: *const usize, _: *mut u32, _: *mut u32) -> HRESULT {
        E_FAIL
    }
    unsafe extern "system" fn rowset_get_data(this: *mut c_void, row: usize, _accessor: usize, data: *mut c_void) -> HRESULT {
        // SAFETY: `this` is the `FakeRowset` this table belongs to, and `data` a `RowBuf` the caller owns.
        unsafe {
            let fake = &*(this as *const FakeRowset);
            fake.reads.set(fake.reads.get() + 1);
            // A row that is given up writes nothing, as a provider that fails.
            if fake.failing.contains(&row) {
                return E_FAIL;
            }
            let buffer = &mut *(data as *mut RowBuf);
            buffer.name_status = DBSTATUS_S_OK;
            buffer.name = FAKE_NAME.as_ptr();
            buffer.path_status = DBSTATUS_S_OK;
            buffer.path = FAKE_PATH.as_ptr();
        }
        HRESULT(0)
    }
    unsafe extern "system" fn rowset_get_next_rows(this: *mut c_void, _: usize, _: isize, _: isize, obtained: *mut usize, rows: *mut *mut usize) -> HRESULT {
        // SAFETY: `this` is the `FakeRowset` this table belongs to; the caller gave a pointer to the
        // count and to an array of `BATCH` handles.
        unsafe {
            let fake = &*(this as *const FakeRowset);
            *obtained = fake.obtained;
            for index in 0..fake.obtained.min(BATCH) {
                *(*rows).add(index) = 100 + index;
            }
            fake.result
        }
    }
    unsafe extern "system" fn rowset_release_rows(this: *mut c_void, count: usize, rows: *const usize, _: *const u32, _: *mut u32, _: *mut u32) -> HRESULT {
        // SAFETY: `this` is the `FakeRowset` this table belongs to, and `rows` holds `count` handles.
        unsafe {
            let fake = &*(this as *const FakeRowset);
            fake.released.borrow_mut().push(std::slice::from_raw_parts(rows, count).to_vec());
        }
        HRESULT(0)
    }
    unsafe extern "system" fn rowset_restart(_: *mut c_void, _: usize) -> HRESULT {
        E_FAIL
    }
    static ROWSET: IRowset_Vtbl = IRowset_Vtbl {
        base__: IUnknown_Vtbl { QueryInterface: no_query, AddRef: no_count, Release: no_count },
        AddRefRows: rowset_add_ref_rows,
        GetData: rowset_get_data,
        GetNextRows: rowset_get_next_rows,
        ReleaseRows: rowset_release_rows,
        RestartPosition: rowset_restart,
    };

    unsafe extern "system" fn accessor_add_ref(_: *mut c_void, _: usize, _: *mut u32) -> HRESULT {
        E_FAIL
    }
    unsafe extern "system" fn accessor_create(_: *mut c_void, _: u32, _: usize, _: *const DbBinding, _: usize, _: *mut usize, _: *mut u32) -> HRESULT {
        E_FAIL
    }
    unsafe extern "system" fn accessor_get_bindings(_: *mut c_void, _: usize, _: *mut u32, _: *mut usize, _: *mut *mut DbBinding) -> HRESULT {
        E_FAIL
    }
    unsafe extern "system" fn accessor_release(this: *mut c_void, handle: usize, _: *mut u32) -> HRESULT {
        // SAFETY: `this` is the `FakeAccessor` this table belongs to.
        unsafe { (*(this as *const FakeAccessor)).released.set(Some(handle)) };
        HRESULT(0)
    }
    static ACCESSOR: IAccessor_Vtbl = IAccessor_Vtbl {
        base__: IUnknown_Vtbl { QueryInterface: no_query, AddRef: no_count, Release: no_count },
        AddRefAccessor: accessor_add_ref,
        CreateAccessor: accessor_create,
        GetBindings: accessor_get_bindings,
        ReleaseAccessor: accessor_release,
    };

    /// What reading one batch came to: the batch, which handles were released (one list per call of
    /// `ReleaseRows`), how many rows were read, and which accessor handle was released.
    type BatchOutcome = (Result<Vec<Option<RawHit>>, Error>, Vec<Vec<usize>>, usize, Option<usize>);

    /// Reads one batch from a rowset that reports `obtained` rows and returns `result`, and in which
    /// `GetData` fails for the handles in `failing`.
    fn read_batch(obtained: usize, result: HRESULT, failing: &[usize]) -> BatchOutcome {
        let rowset = FakeRowset { vtable: &ROWSET, obtained, result, released: RefCell::new(Vec::new()), reads: Cell::new(0), failing: failing.to_vec() };
        let accessor = FakeAccessor { vtable: &ACCESSOR, released: Cell::new(None) };
        // SAFETY: both objects start with a vtable pointer to a table with the layout of their
        // interface, live until the end of this function, and the wrappers are dropped before it (their
        // `Release` does nothing).
        let outcome = unsafe {
            let rowset_interface = IRowset::from_raw(&rowset as *const FakeRowset as *mut c_void);
            let accessor_interface = IAccessor::from_raw(&accessor as *const FakeAccessor as *mut c_void);
            let mut source = RowsetSource { rowset: &rowset_interface, accessor: Accessor { interface: accessor_interface, handle: 7 } };
            let outcome = source.next_batch();
            drop(source);
            outcome
        };
        (outcome, rowset.released.into_inner(), rowset.reads.get(), accessor.released.get())
    }

    /// [`read_batch`] with no row failing, and only whether the batch came back.
    fn one_batch(obtained: usize, result: HRESULT) -> (bool, Vec<Vec<usize>>, usize, Option<usize>) {
        let (outcome, released, reads, accessor) = read_batch(obtained, result, &[]);
        (outcome.is_ok(), released, reads, accessor)
    }

    #[test]
    fn a_row_the_provider_will_not_give_up_is_one_row_lost_and_not_the_whole_batch() {
        // The third of five fails: the batch still comes back, with nothing in its place, and every
        // handle is released, once, the failed one too.
        let (batch, released, reads, accessor) = read_batch(5, HRESULT(0), &[102]);
        let batch = batch.expect("the other rows are read");
        assert_eq!(batch.iter().map(Option::is_some).collect::<Vec<_>>(), [true, true, false, true, true]);
        assert_eq!(batch[0].as_ref().map(|hit| hit.name.as_str()), Some("notes"));
        assert_eq!(reads, 5);
        assert_eq!(released, [vec![100, 101, 102, 103, 104]]);
        assert_eq!(accessor, Some(7));
        // Only the first and only the last.
        let (batch, released, ..) = read_batch(3, HRESULT(0), &[100, 102]);
        assert_eq!(batch.expect("a batch").iter().map(Option::is_some).collect::<Vec<_>>(), [false, true, false]);
        assert_eq!(released, [vec![100, 101, 102]]);
    }

    #[test]
    fn a_batch_in_which_no_row_can_be_read_is_a_failure_and_all_of_it_is_released() {
        // A rowset that is dead fails for every row. That is told to the caller, which has a way to
        // deal with it (the ladder of the worker), and the rows are still let go of.
        let (batch, released, reads, accessor) = read_batch(3, HRESULT(0), &[100, 101, 102]);
        assert_eq!(batch.expect_err("every row failed").code(), E_FAIL);
        assert_eq!(released, [vec![100, 101, 102]]);
        assert_eq!(reads, 3);
        assert_eq!(accessor, Some(7));
        let (batch, released, ..) = read_batch(1, HRESULT(0), &[100]);
        assert!(batch.is_err());
        assert_eq!(released, [vec![100]]);
        // Nothing obtained is no failure and nothing to release, whatever is set to fail.
        let (batch, released, reads, _) = read_batch(0, HRESULT(0x0004_0EC6), &[100]);
        assert_eq!(batch.expect("the end of the rows").len(), 0);
        assert!(released.is_empty());
        assert_eq!(reads, 0);
    }

    #[test]
    fn rows_the_provider_reports_are_released_even_when_it_also_reports_a_failure() {
        // A failing call that says it wrote two handles: both are released, once, and the batch is an error.
        let (ok, released, reads, accessor) = one_batch(2, E_FAIL);
        assert!(!ok);
        assert_eq!(released, [vec![100, 101]]);
        assert_eq!(reads, 0);
        assert_eq!(accessor, Some(7), "the accessor is released too");
        // A failure that says nothing was obtained releases nothing.
        let (ok, released, _, _) = one_batch(0, E_FAIL);
        assert!(!ok);
        assert!(released.is_empty());
    }

    #[test]
    fn a_batch_is_read_and_all_of_it_released_once() {
        let (ok, released, reads, _) = one_batch(5, HRESULT(0));
        assert!(ok);
        assert_eq!(released, [vec![100, 101, 102, 103, 104]]);
        assert_eq!(reads, 5);
        // The end of the rows (a success code, no rows): nothing to release.
        let (ok, released, reads, _) = one_batch(0, HRESULT(0x0004_0EC6));
        assert!(ok && released.is_empty() && reads == 0);
    }

    #[test]
    fn a_provider_that_reports_more_rows_than_the_batch_holds_is_not_believed() {
        // Only the 32 the array can hold are read and released, whatever the count says.
        let (ok, released, reads, _) = one_batch(1_000_000, HRESULT(0));
        assert!(ok);
        assert_eq!(released.len(), 1);
        assert_eq!(released[0], (100..100 + BATCH).collect::<Vec<_>>());
        assert_eq!(reads, BATCH);
        // Also when it fails.
        let (ok, released, _, _) = one_batch(usize::MAX, E_FAIL);
        assert!(!ok);
        assert_eq!(released[0].len(), BATCH);
    }

    #[test]
    fn service_states_are_read_from_their_numbers() {
        assert_eq!(classify_service(4), ServiceState::Running);
        assert_eq!(classify_service(2), ServiceState::Starting);
        assert_eq!(classify_service(1), ServiceState::Stopped);
        assert_eq!(classify_service(3), ServiceState::Stopped);
        assert_eq!(classify_service(99), ServiceState::Unknown);
        assert!(unavailable(ServiceState::Stopped).is_some());
        assert!(unavailable(ServiceState::Missing).is_some());
        assert!(unavailable(ServiceState::Starting).is_some());
        assert!(unavailable(ServiceState::Running).is_none());
        assert!(unavailable(ServiceState::Unknown).is_none());
    }

    #[test]
    fn a_failure_is_explained_without_the_step_or_the_code() {
        let error = Error::new(HRESULT(0x8004_0E14_u32 as i32), "query");
        for phase in [Phase::Connecting, Phase::Asking] {
            // The service is there (or the service manager would not say): "did not answer".
            for state in [ServiceState::Running, ServiceState::Unknown] {
                let explained = explain_with(state, &error, phase);
                let sentence = match (&explained, phase) {
                    (SearchError::Unavailable(text), Phase::Connecting) | (SearchError::Failed(text), Phase::Asking) => text.clone(),
                    other => panic!("{other:?}"),
                };
                assert_eq!(sentence, "Windows Search did not answer.");
            }
            // The service is off, missing or starting: the sentence for that, whatever the phase.
            for state in [ServiceState::Stopped, ServiceState::Missing, ServiceState::Starting] {
                let explained = explain_with(state, &error, phase);
                assert_eq!(explained, SearchError::Unavailable(unavailable(state).expect("a reason").to_string()));
            }
        }
        // Neither the step nor the code reads out of any sentence.
        for state in [ServiceState::Running, ServiceState::Stopped, ServiceState::Missing, ServiceState::Starting, ServiceState::Unknown] {
            let text = explain_with(state, &error, Phase::Asking).to_string();
            assert!(!text.contains("query") && !text.to_lowercase().contains("0x") && !text.contains("80040e14") && !text.contains('('), "{text}");
        }
    }

    #[test]
    fn reading_the_service_state_works_on_any_machine() {
        // Whatever the state is, asking neither fails nor hangs.
        let _ = search_service_state();
    }

    #[test]
    fn the_service_status_structure_is_the_size_windows_expects() {
        // SERVICE_STATUS is seven 32-bit fields.
        assert_eq!(size_of::<ServiceStatus>(), 28);
    }
}
