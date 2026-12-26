//! Whether a PDF opens without a password.
//!
//! The web engine shows PDFs, and asks for the password of one that has one. Quick Preview has no use for that: it leaves the keyboard to
//! File Explorer, so nobody could type the password in. Nothing of the paper is read here but the note on how it is locked, and no
//! password is tried but the empty one. A paper that only forbids copying or printing opens with that.
//!
//! The rules are those of the PDF standard, ISO 32000-2, section 7.6.4, and the letters `O`, `U`, `P` and so on are its own.

use std::ffi::c_void;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::ptr;

windows::core::link!("bcrypt.dll" "system" fn BCryptHash(algorithm: usize, secret: *const u8, secret_length: u32, input: *const u8, input_length: u32, output: *mut u8, output_length: u32) -> i32);
windows::core::link!("bcrypt.dll" "system" fn BCryptGenerateSymmetricKey(algorithm: usize, key: *mut usize, object: *mut u8, object_length: u32, secret: *const u8, secret_length: u32, flags: u32) -> i32);
windows::core::link!("bcrypt.dll" "system" fn BCryptEncrypt(key: usize, input: *const u8, input_length: u32, padding: *const c_void, vector: *mut u8, vector_length: u32, output: *mut u8, output_length: u32, written: *mut u32, flags: u32) -> i32);
windows::core::link!("bcrypt.dll" "system" fn BCryptDestroyKey(key: usize) -> i32);

/// What there is to say of a file that is called a PDF.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Paper {
    Open,
    /// It asks for a password before anything of it can be seen.
    Locked,
    /// It only has the name. The web engine would have nothing but a page that says so.
    Other,
}

/// A PDF says that it is one within so many bytes. Some have something else in front of it.
const HEAD: usize = 1024;
/// The dictionary that says whether a paper is locked is at one end of it, or where the last lines say. This much is read there.
const PLACE: usize = 64 * 1024;
/// How many of the places that look like that dictionary are tried.
const TRIES: usize = 8;
/// How deep one thing may be within another.
const DEPTH: u8 = 8;

/// Looks at the file at `path`, and at all of it only when it is locked. It is taken for open where that cannot be told: the web engine may
/// know better.
pub fn look(path: &str) -> io::Result<Paper> {
    let mut file = File::open(path)?;
    let size = file.metadata()?.len();
    let start = part(&mut file, 0)?;
    if !start[..start.len().min(HEAD)].windows(4).any(|bytes| bytes == b"%PDF") {
        return Ok(Paper::Other);
    }
    let end = part(&mut file, size.saturating_sub(PLACE as u64))?;
    let named = match place(&end) {
        Some(place) if place < size => part(&mut file, place)?,
        _ => Vec::new(),
    };
    if [&start, &end, &named].iter().all(|bytes| last(bytes, b"/Encrypt").is_none()) {
        return Ok(Paper::Open);
    }
    let mut all = Vec::new();
    file.seek(SeekFrom::Start(0))?;
    file.read_to_end(&mut all)?;
    Ok(if is_locked(&all).unwrap_or(false) { Paper::Locked } else { Paper::Open })
}

fn part(file: &mut File, from: u64) -> io::Result<Vec<u8>> {
    let mut bytes = Vec::with_capacity(PLACE);
    file.seek(SeekFrom::Start(from))?;
    file.take(PLACE as u64).read_to_end(&mut bytes)?;
    Ok(bytes)
}

/// The place that the last lines of a PDF name.
fn place(end: &[u8]) -> Option<u64> {
    let word = b"startxref";
    match Reader::new(end, last(end, word)? + word.len()).value(DEPTH)? {
        Value::Number(place) => u64::try_from(place).ok(),
        _ => None,
    }
}

/// Where `what` is in `bytes` for the last time.
fn last(bytes: &[u8], what: &[u8]) -> Option<usize> {
    bytes.windows(what.len()).rposition(|part| part == what)
}

/// Whether the paper asks for a password. None when it is not locked at all, or in a way that cannot be read.
fn is_locked(bytes: &[u8]) -> Option<bool> {
    let mut end = bytes.len();
    for _ in 0..TRIES {
        let at = last(&bytes[..end], b"/Encrypt")?;
        // It belongs to the dictionary after the word "trailer", or in newer papers to that of an object.
        let begins = [&b"trailer"[..], b" obj"].iter().filter_map(|word| Some(last(&bytes[..at], word)? + word.len())).max();
        if let Some(locked) = begins.and_then(|begins| Lock::read(bytes, begins)).map(|lock| lock.asks()) {
            return locked;
        }
        end = at;
    }
    None
}

/// How a paper is locked.
struct Lock {
    /// Which version of the rules, or 0 for others than the standard's.
    revision: i64,
    /// The length of the key, bytes.
    length: usize,
    owner: Vec<u8>,
    user: Vec<u8>,
    rights: u32,
    /// What is known of the paper (its title, its author) is locked too.
    facts: bool,
    /// The name of the paper, which is part of the key.
    id: Vec<u8>,
}

impl Lock {
    /// From the dictionary at `begins`, which ends the paper.
    fn read(bytes: &[u8], begins: usize) -> Option<Lock> {
        let Value::Dictionary(trailer) = Reader::new(bytes, begins).value(DEPTH)? else { return None };
        let id = match trailer.get(b"ID") {
            Some(Value::List(list)) => match list.first()? {
                Value::Bytes(id) => id.clone(),
                _ => return None,
            },
            Some(_) => return None,
            None => Vec::new(),
        };
        let apart;
        let lock = match trailer.get(b"Encrypt")? {
            Value::Dictionary(lock) => lock,
            Value::Object(number, generation) => match object(bytes, *number, *generation)?.value(DEPTH)? {
                Value::Dictionary(lock) => {
                    apart = lock;
                    &apart
                }
                _ => return None,
            },
            _ => return None,
        };
        let bits = lock.number(b"Length");
        let length = match lock.number(b"V").unwrap_or(0) {
            4 => lock.filter_length().or(bits).unwrap_or(128),
            2 | 3 => bits.unwrap_or(40),
            _ => 40,
        };
        Some(Lock {
            revision: if lock.word(b"Filter")? == b"Standard" { lock.number(b"R")? } else { 0 },
            // Some say it in bytes.
            length: usize::try_from(if length < 40 { length } else { length / 8 }).unwrap_or(0).clamp(5, 16),
            owner: lock.bytes(b"O").unwrap_or_default(),
            user: lock.bytes(b"U").unwrap_or_default(),
            rights: lock.number(b"P").unwrap_or(0) as u32,
            facts: lock.word(b"EncryptMetadata") != Some(&b"false"[..]),
            id,
        })
    }

    /// Whether it asks for a password, which is when the empty one is wrong. None if Windows does not have what is needed to tell.
    fn asks(&self) -> Option<bool> {
        let known = |made: Vec<u8>| self.user.starts_with(&made);
        let opens = match self.revision {
            2 => known(rc4(&self.key()?, &NOTHING)),
            3 | 4 => {
                let key = self.key()?;
                let made = digest(MD5, &[&NOTHING[..], &self.id].concat())?;
                known((0..20).fold(made, |made, round| rc4(&key.iter().map(|byte| byte ^ round).collect::<Vec<_>>(), &made)))
            }
            5 => known(digest(SHA256, self.salt()?)?),
            6 => known(hardened(self.salt()?)?),
            // Nothing that the web engine could open either.
            _ => false,
        };
        Some(!opens)
    }

    /// The key that opens the paper if its password is the empty one (algorithm 2).
    fn key(&self) -> Option<Vec<u8>> {
        let mut parts = [&NOTHING[..], &self.owner, &self.rights.to_le_bytes(), &self.id].concat();
        if self.revision >= 4 && !self.facts {
            parts.extend([0xFF; 4]);
        }
        let mut key = digest(MD5, &parts)?;
        for _ in 0..if self.revision == 2 { 0 } else { 50 } {
            key = digest(MD5, &key[..self.length])?;
        }
        key.truncate(self.length);
        Some(key)
    }

    /// What is mixed into the password in the newest versions of the rules. It stands behind what comes of that.
    fn salt(&self) -> Option<&[u8]> {
        self.user.get(32..40)
    }
}

/// What the standard fills a password up with: here, all of it.
const NOTHING: [u8; 32] = [
    0x28, 0xBF, 0x4E, 0x5E, 0x4E, 0x75, 0x8A, 0x41, 0x64, 0x00, 0x4E, 0x56, 0xFF, 0xFA, 0x01, 0x08, 0x2E, 0x2E, 0x00, 0xB6, 0xD0, 0x68, 0x3E, 0x80, 0x2F, 0x0C, 0xA9, 0xFE,
    0x64, 0x53, 0x69, 0x7A,
];

/// The names that Windows has for these, and how many bytes come of them.
const MD5: (usize, usize) = (0x21, 16);
const SHA256: (usize, usize) = (0x41, 32);
const SHA384: (usize, usize) = (0x51, 48);
const SHA512: (usize, usize) = (0x61, 64);
const AES_CBC: usize = 0x1A1;

fn digest((algorithm, length): (usize, usize), bytes: &[u8]) -> Option<Vec<u8>> {
    let mut made = vec![0; length];
    // SAFETY: both are as long as is said, and nothing is kept.
    let status = unsafe { BCryptHash(algorithm, ptr::null(), 0, bytes.as_ptr(), u32::try_from(bytes.len()).ok()?, made.as_mut_ptr(), length as u32) };
    (status >= 0).then_some(made)
}

/// `bytes`, which are a multiple of 16, under AES with a key of 128 bits, each block mixed into the next.
fn aes(key: &[u8], vector: &[u8], bytes: &[u8]) -> Option<Vec<u8>> {
    let (mut handle, mut vector, mut made, mut written) = (0, vector.to_vec(), vec![0; bytes.len()], 0);
    let length = u32::try_from(bytes.len()).ok()?;
    // SAFETY: everything is as long as is said and outlives the calls; the key is given back.
    unsafe {
        if BCryptGenerateSymmetricKey(AES_CBC, &mut handle, ptr::null_mut(), 0, key.as_ptr(), key.len() as u32, 0) < 0 {
            return None;
        }
        let status =
            BCryptEncrypt(handle, bytes.as_ptr(), length, ptr::null(), vector.as_mut_ptr(), vector.len() as u32, made.as_mut_ptr(), length, &mut written, 0);
        BCryptDestroyKey(handle);
        (status >= 0 && written == length).then_some(made)
    }
}

/// RC4. The same again takes it away.
fn rc4(key: &[u8], bytes: &[u8]) -> Vec<u8> {
    let mut state: [u8; 256] = std::array::from_fn(|at| at as u8);
    let mut other = 0u8;
    for at in 0..256 {
        other = other.wrapping_add(state[at]).wrapping_add(key[at % key.len()]);
        state.swap(at, usize::from(other));
    }
    let (mut at, mut other) = (0u8, 0u8);
    let mix = |byte: &u8| {
        at = at.wrapping_add(1);
        other = other.wrapping_add(state[usize::from(at)]);
        state.swap(usize::from(at), usize::from(other));
        byte ^ state[usize::from(state[usize::from(at)].wrapping_add(state[usize::from(other)]))]
    };
    bytes.iter().map(mix).collect()
}

/// What comes of the empty password and this salt by the newest rules, which make trying passwords slow (algorithm 2.B).
fn hardened(salt: &[u8]) -> Option<Vec<u8>> {
    let mut key = digest(SHA256, salt)?;
    for done in 1u32.. {
        let mixed = aes(&key[..16], &key[16..32], &key.repeat(64))?;
        // What is left of the first 16 bytes as one number, divided by 3, is what is left of their sum.
        let rest = mixed[..16].iter().map(|byte| u32::from(*byte)).sum::<u32>() % 3;
        key = digest([SHA256, SHA384, SHA512][rest as usize], &mixed)?;
        if done >= 64 && u32::from(*mixed.last()?) <= done - 32 {
            break;
        }
    }
    key.truncate(32);
    Some(key)
}

/// What stands behind a name in a PDF, as far as it is needed here.
enum Value<'a> {
    /// A name without its stroke, or a word such as `true`.
    Word(&'a [u8]),
    Number(i64),
    Bytes(Vec<u8>),
    List(Vec<Value<'a>>),
    Dictionary(Dictionary<'a>),
    /// It is written somewhere else, under this number.
    Object(u32, u32),
}

struct Dictionary<'a>(Vec<(&'a [u8], Value<'a>)>);

impl<'a> Dictionary<'a> {
    fn get(&self, name: &[u8]) -> Option<&Value<'a>> {
        self.0.iter().find(|(known, _)| *known == name).map(|(_, value)| value)
    }

    fn number(&self, name: &[u8]) -> Option<i64> {
        if let Value::Number(number) = self.get(name)? { Some(*number) } else { None }
    }

    fn word(&self, name: &[u8]) -> Option<&'a [u8]> {
        if let Value::Word(word) = self.get(name)? { Some(word) } else { None }
    }

    fn bytes(&self, name: &[u8]) -> Option<Vec<u8>> {
        if let Value::Bytes(bytes) = self.get(name)? { Some(bytes.clone()) } else { None }
    }

    /// The length of the key as the rules of the fourth version have it: in a dictionary of its own, whose name is behind `StmF`.
    fn filter_length(&self) -> Option<i64> {
        let Value::Dictionary(filters) = self.get(b"CF")? else { return None };
        let Value::Dictionary(filter) = filters.get(self.word(b"StmF")?)? else { return None };
        filter.number(b"Length").filter(|length| *length > 0)
    }
}

/// What the object of this number begins with. The last one counts: a paper that was changed has the older ones in it as well.
fn object(bytes: &[u8], number: u32, generation: u32) -> Option<Reader<'_>> {
    let name = format!("{number} {generation} obj");
    let mut places = bytes.windows(name.len()).enumerate().rev().filter(|(_, part)| *part == name.as_bytes()).map(|(at, _)| at);
    // "16 0 obj" ends like "6 0 obj".
    let at = places.find(|at| *at == 0 || !bytes[at - 1].is_ascii_digit())?;
    Some(Reader::new(bytes, at + name.len()))
}

/// Reads what is written in a PDF. Anyone may have made it, so it goes only so far, and so deep.
struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    fn new(bytes: &'a [u8], from: usize) -> Reader<'a> {
        let rest = &bytes[from.min(bytes.len())..];
        Reader { bytes: &rest[..rest.len().min(PLACE)], at: 0 }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.at).copied()
    }

    fn next(&mut self) -> Option<u8> {
        let byte = self.peek()?;
        self.at += 1;
        Some(byte)
    }

    /// Goes on to the next thing that counts, past spaces and remarks.
    fn skip(&mut self) {
        while let Some(byte) = self.peek() {
            match byte {
                0 | b'\t' | b'\n' | 12 | b'\r' | b' ' => self.at += 1,
                b'%' => self.at += self.bytes[self.at..].iter().take_while(|byte| !matches!(byte, b'\r' | b'\n')).count(),
                _ => break,
            }
        }
    }

    fn word(&mut self) -> &'a [u8] {
        let ends = |byte: &u8| matches!(byte, 0 | b'\t' | b'\n' | 12 | b'\r' | b' ' | b'(' | b')' | b'<' | b'>' | b'[' | b']' | b'{' | b'}' | b'/' | b'%');
        let rest = &self.bytes[self.at..];
        let word = &rest[..rest.iter().position(ends).unwrap_or(rest.len())];
        self.at += word.len();
        word
    }

    fn value(&mut self, depth: u8) -> Option<Value<'a>> {
        let depth = depth.checked_sub(1)?;
        self.skip();
        match self.peek()? {
            b'/' => {
                self.at += 1;
                Some(Value::Word(self.word()))
            }
            b'(' => self.letters().map(Value::Bytes),
            b'<' if self.bytes.get(self.at + 1) == Some(&b'<') => self.dictionary(depth),
            b'<' => self.digits().map(Value::Bytes),
            b'[' => {
                self.at += 1;
                let mut list = Vec::new();
                loop {
                    self.skip();
                    if self.peek()? == b']' {
                        self.at += 1;
                        return Some(Value::List(list));
                    }
                    list.push(self.value(depth)?);
                }
            }
            _ => match self.word() {
                [] => None,
                word => Some(match number(word) {
                    Some(number) => self.object_behind(number).unwrap_or(Value::Number(number)),
                    None => Value::Word(word),
                }),
            },
        }
    }

    /// `6 0 R` is what stands somewhere else under the number 6. Behind any other number, nothing is read.
    fn object_behind(&mut self, first: i64) -> Option<Value<'a>> {
        let from = self.at;
        self.skip();
        let second = number(self.word());
        self.skip();
        if let (Ok(first), Some(Ok(second)), b"R") = (u32::try_from(first), second.map(u32::try_from), self.word()) {
            return Some(Value::Object(first, second));
        }
        self.at = from;
        None
    }

    fn dictionary(&mut self, depth: u8) -> Option<Value<'a>> {
        self.at += 2;
        let mut all = Vec::new();
        loop {
            self.skip();
            match self.next()? {
                b'/' => {
                    let name = self.word();
                    all.push((name, self.value(depth)?));
                }
                b'>' => return (self.next()? == b'>').then_some(Value::Dictionary(Dictionary(all))),
                _ => return None,
            }
        }
    }

    /// Bytes that are written as letters, in round brackets. There may be more brackets in them, in pairs.
    fn letters(&mut self) -> Option<Vec<u8>> {
        self.at += 1;
        let (mut made, mut open) = (Vec::new(), 1);
        loop {
            let byte = self.next()?;
            match byte {
                b'(' => open += 1,
                b')' => open -= 1,
                b'\\' => {
                    made.extend(self.after_a_stroke()?);
                    continue;
                }
                _ => {}
            }
            if open == 0 {
                return Some(made);
            }
            made.push(byte);
        }
    }

    /// What `\` and the next letters stand for. Nothing at the end of a line, which goes on in the next one.
    fn after_a_stroke(&mut self) -> Option<Option<u8>> {
        Some(match self.next()? {
            b'n' => Some(b'\n'),
            b'r' => Some(b'\r'),
            b't' => Some(b'\t'),
            b'b' => Some(8),
            b'f' => Some(12),
            b'\n' => None,
            b'\r' => {
                self.at += usize::from(self.peek() == Some(b'\n'));
                None
            }
            digit @ b'0'..=b'7' => {
                let mut byte = u32::from(digit - b'0');
                for _ in 0..2 {
                    let Some(digit @ b'0'..=b'7') = self.peek() else { break };
                    byte = byte * 8 + u32::from(digit - b'0');
                    self.at += 1;
                }
                Some(byte as u8)
            }
            other => Some(other),
        })
    }

    /// Bytes that are written as digits, in angle brackets.
    fn digits(&mut self) -> Option<Vec<u8>> {
        self.at += 1;
        let mut digits = Vec::new();
        loop {
            match self.next()? {
                b'>' => break,
                byte => digits.extend(char::from(byte).to_digit(16)),
            }
        }
        // A last one without its other half has a 0 there.
        Some(digits.chunks(2).map(|pair| (pair[0] * 16 + pair.get(1).copied().unwrap_or(0)) as u8).collect())
    }
}

fn number(word: &[u8]) -> Option<i64> {
    std::str::from_utf8(word).ok()?.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Locked papers: whether the web engine has asked for a password when it was given them, how they are called inside, and the note on the
    /// lock. Another program than this one has made them, in every way that the standard knows.
    const PAPERS: [(bool, &str, &str); 11] = [
        (true, "da54f5fbe4689f13f79ea70c70d51baa", "<< /Filter /Standard /V 1 /R 2 /Length 40 /P -3904 /O <49daeb7fcdbbef573f2f01154077859c37371249a35e51e84539aa9419a22f61> /U <d2ba25d906baeed3aae95045e015188afe1be8c8fec9895b3370f63d9c3d9268> >>"),
        (false, "0ba2cf5acb9640e040fc7109c0a7cedd", "<< /Filter /Standard /V 1 /R 2 /Length 40 /P -3904 /O <0904d743ecbb173ee461110dca07c5f019574400893767464435b5ba15cfc634> /U <04ac76eac8c0a01cadc8710f67f6941f7cf719962049db06bfe87cb92455c86b> >>"),
        (true, "afe6f9f6883001403eca88d06c48180a", "<< /Filter /Standard /V 2 /R 3 /Length 128 /P -3904 /O <a3d7bcf5e2795d64ee35dda5a25fef277d395a2c2d24ff2b62096d4930cdb080> /U <1e9de286f2ce5b5a05e44faea2b460cd00000000000000000000000000000000> >>"),
        (false, "25122552bfc48fe6b6f5877adb58476b", "<< /Filter /Standard /V 2 /R 3 /Length 128 /P -3904 /O <e30980c9c379a50d357bcdbd282faf4b53590c65074dc985630572673ca059d5> /U <cea0db589437affc06f98e962f9537ec00000000000000000000000000000000> >>"),
        (true, "3ea85aff44c8578425fed14e4fc2acb2", "<< /Filter /Standard /V 4 /R 4 /Length 128 /P -3904 /O <a3d7bcf5e2795d64ee35dda5a25fef277d395a2c2d24ff2b62096d4930cdb080> /U <75aa09a80f7aa348376e17c63c951c1b00000000000000000000000000000000> /CF << /StdCF << /AuthEvent /DocOpen /CFM /AESV2 /Length 16 >> >> /StmF /StdCF /StrF /StdCF >>"),
        (false, "52f3cef32e74f8bf651877f6e2afffd5", "<< /Filter /Standard /V 4 /R 4 /Length 128 /P -3904 /O <e30980c9c379a50d357bcdbd282faf4b53590c65074dc985630572673ca059d5> /U <8d02e79433d7c88bb5c81ec0994a297e00000000000000000000000000000000> /CF << /StdCF << /AuthEvent /DocOpen /CFM /AESV2 /Length 16 >> >> /StmF /StdCF /StrF /StdCF >>"),
        (true, "f1a0b1082be32dc997ade9441fbc3381", "<< /Filter /Standard /V 5 /R 5 /Length 256 /P -3904 /O <e7cbbebca17188f35b88ba13e01ebbfec1bf0fe2db43164b6a4c07ee85d0f8350a5dd3a912fb94c46be4a8e0be8fb0ec> /U <0a77753a11369f901dd8c5afabe4c902347e161c52dc41f75e613f7c36d09df70311f38399ae55b0cceac4ef12f4e6dc> /CF << /StdCF << /AuthEvent /DocOpen /CFM /AESV3 /Length 32 >> >> /StmF /StdCF /StrF /StdCF >>"),
        (false, "a6242c8508cd27cc37fc09d8673c79c5", "<< /Filter /Standard /V 5 /R 5 /Length 256 /P -3904 /O <dcbc0b3c9cd739245fc3ba23f773a4a9796ab4279189de969ba74f03461dfbb1c245ab292929e2ea773ee94a9c096171> /U <5d03c5b91f02767af32e6857ac38233daf78ce50db201f43ff323a6023dfb14599176585120e15b10375e31c0dbcde71> /CF << /StdCF << /AuthEvent /DocOpen /CFM /AESV3 /Length 32 >> >> /StmF /StdCF /StrF /StdCF >>"),
        (true, "60efd4d70b253a8495f51c9343c2cceb", "<< /Filter /Standard /V 5 /R 6 /Length 256 /P -3904 /O <105b7e69487a13666c28f8ed4d64cde62d546fca3f31098d4ebaac4722cc2959047ec5b52e4aa6117ade506e5d07de27> /U <cf51ab698e92e6ecc367a91b53fe21148679c22606ca884121d250e857a2ba0b0e52fd3068e7ae09230371a2d82429e6> /CF << /StdCF << /AuthEvent /DocOpen /CFM /AESV3 /Length 32 >> >> /StmF /StdCF /StrF /StdCF >>"),
        (false, "0c587558a13142cebfa972b2c0daaeac", "<< /Filter /Standard /V 5 /R 6 /Length 256 /P -3904 /O <ca150ca6707b3e2cf2e8998f2af51ee73a5a21c9e14fc7ce26bef623e3c246f23fa1b1d201a65c685b3ccbd9855a0b0b> /U <f4851c98de98a4961cb2531336c8f9a35dbe42d4f993d537c7defcce966e3d5e8b869e8300535a511cbcd6cf34d01864> /CF << /StdCF << /AuthEvent /DocOpen /CFM /AESV3 /Length 32 >> >> /StmF /StdCF /StrF /StdCF >>"),
        (false, "2ce68cf94515fc681c35bbf021e5ae8b", "<< /Filter /Standard /V 4 /R 4 /Length 128 /P -3904 /O <e30980c9c379a50d357bcdbd282faf4b53590c65074dc985630572673ca059d5> /U <99fc0db3aa6756f1fa0712e1449b514200000000000000000000000000000000> /CF << /StdCF << /AuthEvent /DocOpen /CFM /AESV2 /Length 16 >> >> /StmF /StdCF /StrF /StdCF /EncryptMetadata false >>"),
    ];

    fn paper(id: &str, note: &[u8]) -> Vec<u8> {
        let end = format!("trailer\n<< /Size 7 /Root 1 0 R /Encrypt 6 0 R /ID [<{id}> <{id}>] >>\nstartxref\n0\n%%EOF");
        [b"%PDF-1.7\n16 0 obj\n<< /Filter /Standard >>\nendobj\n6 0 obj\n", note, b"\nendobj\n26 0 obj null endobj\n", end.as_bytes()].concat()
    }

    #[test]
    fn it_asks_for_a_password_where_the_web_engine_does() {
        for (asks, id, note) in PAPERS {
            assert_eq!(is_locked(&paper(id, note.as_bytes())), Some(asks), "{note}");
        }
    }

    #[test]
    fn it_is_found_wherever_a_program_may_have_put_it() {
        let (_, id, note) = PAPERS[3];
        // With letters instead of digits, which most programs prefer.
        let mut letters = Vec::new();
        for piece in note.split(['<', '>']) {
            if piece.len() < 32 || piece.contains('/') {
                letters.extend(piece.bytes());
                continue;
            }
            letters.push(b'(');
            for pair in piece.as_bytes().chunks(2) {
                let byte = u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap();
                match byte {
                    b'(' | b')' | b'\\' => letters.extend([b'\\', byte]),
                    b'\r' => letters.extend(b"\\r\\\r\n"),
                    0 => letters.extend(b"\\000"),
                    1..=31 => letters.extend(format!("\\{byte:03o}").bytes()),
                    _ => letters.push(byte),
                }
            }
            letters.push(b')');
        }
        let letters = [b"<<", letters.as_slice(), b">>"].concat();
        assert!(letters.contains(&b'('));
        assert_eq!(is_locked(&paper(id, &letters)), Some(false), "{}", String::from_utf8_lossy(&letters));
        // In the dictionary itself.
        let whole = format!("%PDF-1.7\ntrailer << /Encrypt {note} % a remark >>\n/ID [<{id}><{id}>] >>");
        assert_eq!(is_locked(whole.as_bytes()), Some(false));
        // In the object that takes the place of that dictionary, and with an older one of the same number before it.
        let newer = format!("%PDF-1.7\n6 0 obj << /Filter /Standard /R 3 >> endobj 6 0 obj {note} endobj 9 0 obj << /Type /XRef /Encrypt 6 0 R/ID[<{id}><{id}>]>> stream ");
        assert_eq!(is_locked(newer.as_bytes()), Some(false));
    }

    #[test]
    fn what_cannot_be_read_is_left_to_the_web_engine() {
        for text in ["", "%PDF-1.7\ntrailer << /Root 1 0 R >>", "trailer << /Encrypt 6 0 R >>", "trailer << /Encrypt", "/Encrypt 6 0 R", "trailer << /Encrypt (no) >>"] {
            assert_eq!(is_locked(text.as_bytes()), None, "{text}");
        }
        // Locked with something that is no password. The web engine cannot open it at all.
        assert_eq!(is_locked(b"trailer << /Encrypt << /Filter /Adobe.PubSec /V 4 >> >>"), Some(true));
    }

    #[test]
    fn a_paper_that_someone_has_tampered_with_does_no_harm() {
        let (_, id, note) = PAPERS[8];
        let whole = paper(id, note.as_bytes());
        for at in 0..whole.len() {
            is_locked(&whole[..at]);
            let mut changed = whole.clone();
            for byte in [0, b'<', b'(', b'[', b'\\', b'9', 0xFF] {
                changed[at] = byte;
                is_locked(&changed);
            }
        }
        for deep in ["[", "<< /A ", "(", "<"] {
            assert_eq!(is_locked(format!("trailer << /Encrypt {}", deep.repeat(100_000)).as_bytes()), None, "{deep:?}");
        }
        let long = format!("trailer << /Encrypt << /Filter /Standard /V 4 /R 4 /Length -99999999999 /P {} /O () /U () >> >>", i64::MIN);
        assert_eq!(is_locked(long.as_bytes()), Some(true));
        is_locked("/Encrypt ".repeat(20_000).as_bytes());
    }

    #[test]
    fn a_file_is_looked_at_where_it_says() {
        let path = std::env::temp_dir().join(format!("wowos-pdf-{}.pdf", std::process::id()));
        let look = |bytes: &[u8]| {
            std::fs::write(&path, bytes).expect("the file is written");
            look(&path.to_string_lossy()).expect("it is there")
        };
        assert_eq!(look(b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n"), Paper::Open);
        assert_eq!(look(&[&[b' '; 900][..], b"%PDF-1.4\n"].concat()), Paper::Open);
        assert_eq!((look(b""), look(b"<!doctype html><title>Sign in</title>")), (Paper::Other, Paper::Other), "a download that never came, and a page in its place");
        assert_eq!(look(&[&[b' '; 2000][..], b"%PDF-1.4\n"].concat()), Paper::Other);
        for (asks, id, note) in [PAPERS[8], PAPERS[9]] {
            let expected = if asks { Paper::Locked } else { Paper::Open };
            let whole = paper(id, note.as_bytes());
            assert_eq!(look(&whole), expected);
            // Far from both ends, as in a long paper of the newer kind.
            let far = [&whole[..9], &vec![b' '; 100_000], &whole[9..whole.len() - 17], &vec![b' '; 100_000], b"\nstartxref\n100009\n%%EOF"].concat();
            assert_eq!(look(&far), expected);
        }
        let _ = std::fs::remove_file(&path);
        assert!(super::look(&path.to_string_lossy()).is_err());
    }
}
