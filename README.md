# vØrk Contacts

An address book on [vØrk storage](https://github.com/vooteleaer/vork-storage): the `type=contact` records of storage ADR-0024 in your own library `me` (every device of yours has them) and in shared libraries (a family's address book is a club's library).

> A demo app of vØrk storage, the storage that runs as an app on [vØrk](https://github.com/vooteleaer/vork). Ported from retifs-contacts, the same app for vØrk storage's predecessor.
>
> **Get it** from the [releases](https://github.com/vooteleaer/vork-contacts/releases): Android (`.apk`) and Debian and Ubuntu (`.deb`, Debian 13 / Ubuntu 24.04 and newer), beside vØrk and [vØrk storage](https://github.com/vooteleaer/vork-storage/releases).

- A list, searchable, of the contacts in all your libraries or one.
- A card to read and edit one: names, organisation, birthday, labelled emails, phone numbers and addresses, a note.
- **Related:** the photos a person is in (`person:<contact id>`) and the events they're at (`attendee:<contact id>`), in any of your libraries. Any of those photos can be their profile picture (`photo = <photo record id>`; nothing is copied).
- **Same person twice:** contacts brought from a phone, from Google and from another phone are found (a number or an address in common and names that agree: sure; only the full name the same: maybe) and put together: one contact with every number and address, a choice where they disagree (two birthdays), the photos they're in and events they're at moved to it. The sure ones that disagree on nothing at once.
- **Profile pictures:** a contact's own (set on a phone), else their face cut from a photo they're in; any photo of them can be it.
- Updates as the libraries change, here or on another device.

`core/` talks to `vorkd` through libvork; `gtk/` is the Linux front end (GTK 4, libadwaita); `android/` the Android app (`org.vork.contacts`, Compose), which reaches vØrk storage through the vØrk storage app (`powershell -File androiduild-apk.ps1 [-Abis arm64-v8a] [-Release]`). The vØrk storage app uses `core/` for Android's own Contacts too (the dialer and every app that reads them, profile pictures both ways); others (Windows, Haiku) come later over the same core. `cargo run -p vork-contacts-core --example dupes LIBRARY` says, reading only, who's in a library twice.

It builds against the [vork-storage](https://github.com/vooteleaer/vork-storage) repository checked out next to this one (`../vork-storage`). Build the GTK app on Linux (or WSL): `cargo build -p vork-contacts-gtk`. For demos, `VORK_CONTACTS_OPEN=<name>` opens a contact and `VORK_CONTACTS_SNAPSHOT=<file.png>` draws the window to a file every 2 s.

## License

[MIT](LICENSE)
