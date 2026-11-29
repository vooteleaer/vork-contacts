//! Read-only: the contacts of LIBRARY that are one person, as the app would
//! offer them to merge.
//!
//!     cargo run -p vork-contacts-core --example dupes LIBRARY

fn main() {
    let ns = std::env::args().nth(1).expect("a library");
    let book = vork_contacts_core::Book::new();
    let list = book.contacts(&[ns.clone()]).expect("its contacts");
    let groups = vork_contacts_core::dupes::find(&list);
    let (sure, maybe): (Vec<_>, Vec<_>) = groups.iter().partition(|g| g.sure);
    let extra = |g: &[&vork_contacts_core::dupes::Duplicates]| g.iter().map(|g| g.members.len() - 1).sum::<usize>();
    println!("{} contacts; sure: {} groups ({} extra copies); maybe (same full name only): {} groups ({} extra)", list.len(), sure.len(), extra(&sure), maybe.len(), extra(&maybe));
    let mut conflicts = 0;
    for g in &sure {
        let m = vork_contacts_core::dupes::merge(&g.members.iter().map(|&i| &list[i]).collect::<Vec<_>>());
        if !m.choices.is_empty() {
            conflicts += 1;
        }
    }
    println!("sure groups needing a choice (values that differ): {conflicts}");
    for g in sure.iter().take(4).chain(maybe.iter().take(3)) {
        let names: Vec<String> = g.members.iter().map(|&i| list[i].display_name()).collect();
        let m = vork_contacts_core::dupes::merge(&g.members.iter().map(|&i| &list[i]).collect::<Vec<_>>());
        println!("  {} {:?} choices {:?}", if g.sure { "sure " } else { "maybe" }, names, m.choices.iter().map(|(k, v)| format!("{k}: {}", v.join(" | "))).collect::<Vec<_>>());
    }
}
