---
tags:
  - tab_bar
---
# `fancy_tab_bar_style = "Default"`

{{since('nightly')}}

Sets the style of the tab bar when
[use_fancy_tab_bar](use_fancy_tab_bar.md) is `true`:

* `"Default"` - tabs sized to their titles.
* `"Gnome"` - tabs in the style of GNOME's libadwaita: tabs of equal width
  fill the bar, with centered titles, a close button on the active tab and
  on hover, and the new tab button on the left. The window can be dragged
  by its tabs.

```lua
config.fancy_tab_bar_style = 'Gnome'
```

The `"Gnome"` style pairs well with
[integrated_title_button_style = "Gnome"](integrated_title_button_style.md)
and with `window_frame.font` set to the GTK UI font.

Its colors come from
[colors.tab_bar](../../../appearance.md#tab-bar-appearance--colors), and
`inactive_tab_edge` colors the separators between tabs. Inactive tabs and
the new tab button have no background except on hover, so only the text
colors of `inactive_tab` and `new_tab` apply. To match libadwaita, blend the
title bar background with its foreground color: 10% for `active_tab` and
`inactive_tab_edge`, 7% for `inactive_tab_hover` and `new_tab_hover`.
