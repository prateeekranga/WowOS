# Security

WowOS runs on your desktop with your own rights. It hides the Windows taskbar, listens for a few keys and
starts the apps you click, so a mistake in it can matter. Reports are welcome.

## Which versions get fixes

WowOS is early and has no released builds yet. Fixes go into `main`. If you build from source, build from
the newest commit.

## How to report

Please do not open a public issue for something that could be used against other people.

Use **Report a vulnerability** on the repository's
[Security page](https://github.com/prateeekranga/WowOS/security/advisories/new). Only the maintainers see
what you write there.

Say, as far as you know it:

- what somebody could do, and what they need for it (a file you open, a web page, another program that
  already runs as you);
- the steps to see it, and the version or commit of WowOS;
- your Windows version (run `winver`).

Leave out anything personal. The log (`%LOCALAPPDATA%\WowOS\logs\wowos.log`) is written without the names of
your apps, windows and files, but read it before you send it.

You should have an answer within a week. This is a small project without paid staff, so a fix can take
longer than that. You are told when it is in, and you are named in the note about it if you want to be.

## What counts

- A way for a file, a web page or another program without your rights to make WowOS start something,
  read something or change a setting.
- A way for the pages that draw WowOS's windows to reach what they should not: a path, a program that is
  not a known app, or the network. The rules they are held to are under "Rules for a change" in
  [CONTRIBUTING.md](CONTRIBUTING.md#rules-for-a-change).
- WowOS contacting any computer but your own. It should make no network requests at all: see
  [Privacy](README.md#privacy).
- Personal details in the log: names of apps, windows, files or folders, or what you searched for.

## What does not

- A taskbar that stays hidden, a wallpaper that is not put back, or a crash. These are bugs, and they matter:
  please [open an issue](https://github.com/prateeekranga/WowOS/issues/new/choose), and read
  [Getting the taskbar back](README.md#getting-the-taskbar-back) first.
- What a program can do that already runs with your rights and could do the same without WowOS.
- An antivirus program that flags a build you made yourself. Say which one and what it calls the file, in an
  ordinary issue.
