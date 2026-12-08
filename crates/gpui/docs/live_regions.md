# Live regions

A live region asks the platform to announce a node when its content changes,
without moving focus. Use one for text a sighted user would notice appearing on
its own: a notification toast, an error inside a dialog, a status line that
flips to "Connection lost".

## Declaring one

`StatefulInteractiveElement::aria_live`
(`crates/gpui/src/elements/div.rs:1253`) stores an [`accesskit::Live`] value on
the element, and `Div`'s semantic pass writes it to the node
(`crates/gpui/src/elements/div.rs:1698`). Like the rest of the semantic tree, it
exists only under the `accessibility` Cargo feature.

```rust
use gpui::{StatefulInteractiveElement as _, accesskit::Role, div};

div()
    .id("save-status")
    .role(Role::Status)
    .aria_label("Document saved") // the announcement reads this; see below
    .aria_live(gpui::accesskit::Live::Polite);
```

| Value             | Meaning                                   | Use for                                          |
| ----------------- | ----------------------------------------- | ------------------------------------------------ |
| `Live::Off`       | Not a live region; the default            | everything else                                  |
| `Live::Polite`    | Announced when the user is otherwise idle | toasts, background progress, non-blocking status |
| `Live::Assertive` | Announced immediately, interrupting       | errors and alerts the user has to act on         |

## A name is part of the contract

Native adapters announce a node's _name_, and they skip nodes that have none:

- `accesskit_macos` 0.27.3 (`event.rs:237`) queues an announcement on
  `node_added` only when `label()` returns `Some`.
- `accesskit_windows` 0.35.3 (`adapter.rs:256`) raises
  `UIA_LiveRegionChangedEventId` only when `name()` returns `Some`.
- `accesskit_unix` 0.24.2 has no live-region handling at all, so Linux announces
  nothing today; the node is still present in the tree.

So `aria_live` without `aria_label` is silently inert on macOS and Windows. Attach
both to the same node, and put the value on the node whose content changes — a
stable wrapper that never changes announces nothing.

## Roles that pair with it

`Live` says _when_ to announce; the role says _what_ the node is. `Role::Status`
matches polite status text, and `Role::AlertDialog` covers a dialog whose arrival
itself is the announcement. `Role::Alert` is the shorter form when there is no
dialog.

## What ZZZ already declares

| Component                                                                                 | Role                | Live        |
| ----------------------------------------------------------------------------------------- | ------------------- | ----------- |
| [`AnnouncementToast`] (`crates/ui/src/components/notification/announcement_toast.rs:166`) | `Role::Status`      | `Polite`    |
| [`AlertModal`] (`crates/ui/src/components/notification/alert_modal.rs:137`)               | `Role::AlertDialog` | `Assertive` |

The toast applies `aria_label` only when the caller supplied a label, so a toast
built with neither a label nor a description is not announced — its role is still
in the tree. `AlertModal` derives the accessible name from `accessibility_label`
(`crates/ui/src/components/notification/alert_modal.rs:115`, falling back to
`title`), so a title-bearing alert always carries the name alongside `Assertive`.

## Testing

Assert the role, the name and the live value on the same node; `Live` alone
passes a naive test while the adapter drops it.

```sh
cargo test --locked -p gpui --lib --features accessibility
cargo test --locked -p ui --features accessibility
```

`crates/ui/tests/accessibility.rs:828` pins `Assertive` on the alert dialog and
`:839` pins `Polite` on the status toast, each next to its expected label.

[`AlertModal`]: ../../ui/src/components/notification/alert_modal.rs
[`AnnouncementToast`]: ../../ui/src/components/notification/announcement_toast.rs
[`accesskit::Live`]: ../src/gpui.rs
