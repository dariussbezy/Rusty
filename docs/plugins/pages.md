# Pages with Discord's components

A plugin can open a page of its own, built from the same components Discord's settings use: titled groups of rows, switch, checkbox and radio rows, rows with an arrow or a value, and Discord's buttons. Phones draw them from Discord's own layouts, so a plugin's page looks like the rest of Discord and like Valenced's `TableRowGroup`, `TableRow`, `TableSwitchRow`, `TableCheckboxRow`, `TableRadioGroup` and `Button`.

Nothing here needs a change to Rusty: every plugin gets the same components.

| Valenced (`Design`) | Script plugin node | Component plugin (`design`) |
| --- | --- | --- |
| `TableRowGroup title description` | `{ type: "group", title, description, children }` | `design.group(tag, title, description)` |
| `TableRow label subLabel icon arrow` | `{ type: "tableRow", label, subLabel, icon, trailing: "arrow" }` | `design.row(tag, { trailing: arrow, .. })` |
| `TableRow` with a value at its end | `trailing: { value: "Dark" }` | `trailing: value("Dark")` |
| `TableSwitchRow value onValueChange` | `trailing: { switch: on }`, `onChange(on)` | `trailing: switch(on)`, `toggled` event |
| `TableCheckboxRow checked` | `trailing: { checkbox: on }`, `onChange(on)` | `trailing: checkbox(on)` |
| `TableRadioGroup` / `TableRadioRow` | one row per choice, `trailing: { radio: chosen }` | `trailing: radio(chosen)` |
| `TableRow variant="danger"` | `danger: true` | `danger: true` |
| `Button variant size` | `{ type: "button", text, variant, size, grow }` | `design.button(tag, { variant, size, grow, .. })` |
| `Stack`, `Text`, `TextInput` | `column`, `row`, `text`, `input` | `ui.node.create` with `column`, `row`, `text`, `input` |

Button variants are `primary` (blurple), `secondary`, `tertiary` (no fill) and `destructive` (red); sizes are `sm`, `md` and `lg`. `grow` spreads a button across its row, like a page's main action.

## Script plugins

`phoenix.ui.openPage({ title, root })` draws `root` and returns `update(root)` and `close()`. `update` redraws the page in place: views that keep their kind and place stay, so a text box keeps its focus. Keep the page's state in variables and call one function that builds the tree:

```ts
let notify = true;
let mode = "all";

function page(): Phoenix.UiNode {
  return {
    type: "column",
    gap: "lg",
    children: [
      {
        type: "group",
        title: "Notifications",
        description: "Rusty only notifies you inside Discord.",
        children: [
          {
            type: "tableRow",
            label: "Notify me",
            subLabel: "When someone mentions a keyword",
            trailing: { switch: notify },
            onChange: on => {
              notify = on;
              handle.update(page());
            },
          },
          ...["all", "mentions", "none"].map(choice => ({
            type: "tableRow" as const,
            label: choice[0].toUpperCase() + choice.slice(1),
            trailing: { radio: mode === choice },
            onChange: () => {
              mode = choice;
              handle.update(page());
            },
          })),
        ],
      },
      { type: "button", text: "Clear history", variant: "destructive", grow: true, onPress: clear },
    ],
  };
}

const handle = phoenix.ui.openPage({ title: "Keyword Notify", root: page() });
```

A switch or checkbox row calls `onChange` with its new state, and a radio row calls it with `true`; any other row calls `onPress`. Icons are `res://` drawables (`"res://ic_mana_bell"`) or image links the plugin may load. Pages built from `sections` still work, and are what Desktop Phoenix draws.

## React-style pages

`phoenix.ui.render(title, Component)` draws a page from function components, the way a Valenced plugin builds a screen, with `useState`, `useReducer`, `useRef`, `useEffect`, `useMemo` and `useCallback`. Valenced's Design names are in `phoenix.ui.components` and take Valenced's props, drawn with Discord's components:

```tsx
/** @jsx phoenix.ui.h */
/** @jsxFrag phoenix.ui.Fragment */
const { Stack, TableRowGroup, TableSwitchRow, TableRow, TableRadioGroup, TableRadioRow, Button } =
  phoenix.ui.components!;
const { useState } = phoenix.ui;

function Settings() {
  const [notify, setNotify] = useState(true);
  const [mode, setMode] = useState("all");
  return (
    <Stack spacing={24}>
      <TableRowGroup title="Notifications" description="Only inside Discord.">
        <TableSwitchRow label="Notify me" subLabel="On keywords" value={notify} onValueChange={setNotify} />
        <TableRow label="Keywords" icon="TextIcon" arrow onPress={openKeywords} />
      </TableRowGroup>
      <TableRadioGroup title="Mode" value={mode} onChange={setMode}>
        <TableRadioRow label="All" value="all" />
        <TableRadioRow label="Mentions" value="mentions" />
      </TableRadioGroup>
      <Button text="Clear history" variant="destructive" onPress={clear} />
    </Stack>
  );
}

phoenix.ui.render("Keyword Notify", Settings);
```

With esbuild, set `jsxFactory` to `phoenix.ui.h` and `jsxFragment` to `phoenix.ui.Fragment` (or use the comments above). Icons are Discord's names (`CopyIcon`) or `res://` drawables. A component can also return `UiNode`s directly. It is the same page as `openPage({ root })`, so it draws only Discord's components listed above: there is no `View` with free styles.

## Component plugins

The `design` interface makes the same components as `ui` nodes, so they go in the same trees and pages. A group's children are drawn as its rows. Change one with `set-group`, `set-row` or `set-button`, and the page redraws.

```rust
use crate::sunbird::plugin::{design, ui};

let column = ui::Component::Column(ui::Stack {
   gap: ui::Space::Lg,
   align: ui::Align::Stretch,
   wrap: false,
});
let root = ui::Node::create(Tag::Page.into(), &column)?;
let group = design::group(Tag::Group.into(), Some("Notifications"), None)?;
let notify = design::row(Tag::Notify.into(), &design::TableRow {
   label: "Notify me".into(),
   sub_label: Some("When someone mentions a keyword".into()),
   icon: None,
   trailing: design::Trailing::Switch(settings.notify),
   danger: false,
   disabled: false,
})?;
group.insert(&notify, None);
root.insert(&group, None);
ui::open_page("Keyword Notify", &root)?;
```

A row's tag gets `press`, or `toggled` with the new state for a switch, checkbox or radio; a button's gets `press`.

Plugins built before `design` existed still load. A plugin that imports `design` needs a Rusty that has it.

## Settings groups

The settings page groups settings under headings the same way. See [Settings](settings.md#groups).
