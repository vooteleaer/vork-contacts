# vØrk Contacts

An address book on [vØrk storage](https://github.com/vooteleaer/vork-storage): the `type=contact` records of storage ADR-0024 in your own library `me` (every device of yours has them) and in shared libraries (a family's address book is a club's library).

> A demo app of vØrk storage, the storage that runs as an app on [vØrk](https://github.com/vooteleaer/vork). Ported from retifs-contacts, the same app for vØrk storage's predecessor.

- A list, searchable, of the contacts in all your libraries or one.
- A card to read and edit one: names, organisation, birthday, labelled emails, phone numbers and addresses, a note.
- **Related:** the photos a person is in (`person:<contact id>`) and the events they're at (`attendee:<contact id>`), in any of your libraries. Any of those photos can be their profile picture (`photo = <photo record id>`; nothing is copied).
- Updates as the libraries change, here or on another device.

`core/` talks to `vorkd` through libvork; `gtk/` is the Linux front end (GTK 4, libadwaita). The vØrk Android app uses `core/` for Android's own Contacts; others (Windows, Haiku) come later over the same core.

It builds against the [vork-storage](https://github.com/vooteleaer/vork-storage) repository checked out next to this one (`../vork-storage`). Build the GTK app on Linux (or WSL): `cargo build -p vork-contacts-gtk`. For demos, `VORK_CONTACTS_OPEN=<name>` opens a contact and `VORK_CONTACTS_SNAPSHOT=<file.png>` draws the window to a file every 2 s.

## License

[MIT](LICENSE)
