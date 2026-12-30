//! fancy_tab_bar_style = "Gnome": a tab bar in the style of libadwaita's
//! AdwTabBar with expand-tabs, as in Ghostty and Ptyxis.
//!
//! Tabs share the width of the bar equally, titles are centered, tabs are
//! rounded on all sides and float in the middle of the bar, inactive tabs
//! are divided by short separators, the close button shows on the active
//! tab and on hover, and the new tab button sits on the left.
//!
//! Sizes are in px at 96 dpi, as in libadwaita's stylesheet, and scale with dpi.

use crate::customglyph::*;
use crate::tabbar::{TabBarItem, TabEntry};
use crate::termwindow::box_model::*;
use crate::termwindow::render::corners::*;
use crate::termwindow::render::window_buttons::{gnome, window_button_element};
use crate::termwindow::UIItemType;
use crate::utilsprites::RenderMetrics;
use config::{Dimension, DimensionContext, TabBarColors};
use std::rc::Rc;
use wezterm_font::LoadedFont;
use wezterm_term::color::{ColorAttribute, ColorPalette};
use window::color::LinearRgba;
use window::IntegratedTitleButtonAlignment;

/// Height of the tab bar: a libadwaita header bar
const BAR_HEIGHT: f32 = 46.;
/// Height of a tab
const TAB_HEIGHT: f32 = 34.;
const TAB_RADIUS: f32 = 8.;
/// Space between a tab and a separator
const TAB_GAP: f32 = 3.;
/// Keeps the close button 3px from the edge of the tab
const TAB_PADDING: f32 = 3.;
const SEPARATOR_HEIGHT: f32 = 24.;
/// Padding of the bar at its ends: window buttons have a margin of their own
const BAR_PADDING_LEFT: f32 = 6.;
const BAR_PADDING_RIGHT: f32 = 3.;
/// Close button: a 24px circle around an 8px cross
const CLOSE_ICON: f32 = 8.;
const CLOSE_PADDING: f32 = 8.;
/// New tab button: a 34px button with rounded corners around a 16px icon
const NEW_TAB_ICON: f32 = 16.;
const NEW_TAB_PADDING: f32 = 9.;
const BUTTON_RADIUS: f32 = 6.;

/// A filled rectangle from (x0, y0) to (x1, y1) on a 16x16 grid
macro_rules! rect {
    ($x0:expr, $y0:expr, $x1:expr, $y1:expr) => {
        Poly {
            path: &[
                PolyCommand::MoveTo(BlockCoord::Frac($x0, 16), BlockCoord::Frac($y0, 16)),
                PolyCommand::LineTo(BlockCoord::Frac($x1, 16), BlockCoord::Frac($y0, 16)),
                PolyCommand::LineTo(BlockCoord::Frac($x1, 16), BlockCoord::Frac($y1, 16)),
                PolyCommand::LineTo(BlockCoord::Frac($x0, 16), BlockCoord::Frac($y1, 16)),
                PolyCommand::Close,
            ],
            intensity: BlockAlpha::Full,
            style: PolyStyle::Fill,
        }
    };
}

/// libadwaita's tab-new-symbolic: a square with a plus inside, in 2px lines
const NEW_TAB_ICON_POLY: &[Poly] = &[
    rect!(0, 0, 16, 2),
    rect!(0, 14, 16, 16),
    rect!(0, 0, 2, 16),
    rect!(14, 0, 16, 16),
    rect!(7, 4, 9, 12),
    rect!(4, 7, 12, 9),
];

/// Scales sizes in px at 96 dpi to whole pixels at the window's dpi, the
/// same way for layout math and for element dimensions
#[derive(Clone, Copy)]
struct Scale(f32);

impl Scale {
    fn px(self, n: f32) -> f32 {
        (n * self.0 / 96.).round()
    }

    fn dim(self, n: f32) -> Dimension {
        Dimension::Pixels(self.px(n))
    }
}

/// Height of the tab bar in pixels at the given dpi
pub fn bar_height(dpi: f32) -> f32 {
    Scale(dpi).px(BAR_HEIGHT)
}

fn rounded(radius: Dimension) -> Corners {
    let corner = |poly| SizedPoly {
        width: radius,
        height: radius,
        poly,
    };
    Corners {
        top_left: corner(TOP_LEFT_ROUNDED_CORNER),
        top_right: corner(TOP_RIGHT_ROUNDED_CORNER),
        bottom_left: corner(BOTTOM_LEFT_ROUNDED_CORNER),
        bottom_right: corner(BOTTOM_RIGHT_ROUNDED_CORNER),
    }
}

/// Colors for a box with rounded corners: the corners are painted in the
/// border color, so it has to match the background
fn filled(bg: LinearRgba, text: InheritableColor) -> ElementColors {
    ElementColors {
        border: BorderColor::new(bg),
        bg: bg.into(),
        text,
    }
}

fn horizontal(left: Dimension, right: Dimension) -> BoxDimension {
    BoxDimension {
        left,
        right,
        top: Dimension::Pixels(0.),
        bottom: Dimension::Pixels(0.),
    }
}

impl crate::TermWindow {
    pub fn build_gnome_tab_bar(&self, palette: &ColorPalette) -> anyhow::Result<ComputedElement> {
        let dpi = self.dimensions.dpi as f32;
        let scale = Scale(dpi);
        let tab_bar_height = self.tab_bar_pixel_height()?;
        let font = self.fonts.title_font()?;
        let metrics = RenderMetrics::with_font_metrics(&font.metrics());
        let items = self.tab_bar.items();
        let colors = self
            .config
            .colors
            .as_ref()
            .and_then(|c| c.tab_bar.as_ref())
            .cloned()
            .unwrap_or_else(TabBarColors::default);

        let (bar_bg, bar_fg) = if self.focused.is_some() {
            (
                self.config.window_frame.active_titlebar_bg,
                self.config.window_frame.active_titlebar_fg,
            )
        } else {
            (
                self.config.window_frame.inactive_titlebar_bg,
                self.config.window_frame.inactive_titlebar_fg,
            )
        };
        let bar_bg = bar_bg.to_linear();
        let bar_colors = ElementColors {
            border: BorderColor::default(),
            bg: bar_bg.into(),
            text: bar_fg.to_linear().into(),
        };

        let border = self.get_os_border();
        let bar_width =
            self.dimensions.pixel_width as f32 - (border.left + border.right).get() as f32;
        let context = LayoutContext {
            height: DimensionContext {
                dpi,
                pixel_max: self.dimensions.pixel_height as f32,
                pixel_cell: metrics.cell_size.height as f32,
            },
            width: DimensionContext {
                dpi,
                pixel_max: self.dimensions.pixel_width as f32,
                pixel_cell: metrics.cell_size.width as f32,
            },
            bounds: euclid::rect(border.left.get() as f32, 0., bar_width, tab_bar_height),
            metrics: &metrics,
            gl_state: self.render_state.as_ref().unwrap(),
            zindex: 10,
        };
        let measure = |element: &Element| -> anyhow::Result<f32> {
            Ok(self.compute_element(&context, element)?.bounds.width())
        };

        let status = |item: &TabEntry| -> Element {
            Element::with_line(&font, &item.title, palette)
                .vertical_align(VerticalAlign::Middle)
                .item_type(UIItemType::TabBar(TabBarItem::None))
                .padding(horizontal(Dimension::Cells(0.5), Dimension::Cells(0.5)))
                .colors(bar_colors.clone())
        };
        let window_button = |item: &TabEntry| -> Option<Element> {
            match item.item {
                TabBarItem::WindowButton(button) => Some(window_button_element(
                    button,
                    self.window_state.contains(window::WindowState::MAXIMIZED),
                    &font,
                    &metrics,
                    &self.config,
                    self.dimensions.dpi,
                )),
                _ => None,
            }
        };
        let buttons_at_left =
            self.config.integrated_title_button_alignment == IntegratedTitleButtonAlignment::Left;

        // Everything around the tabs
        let mut left = vec![];
        let mut right = vec![];
        let mut tabs = vec![];
        if buttons_at_left {
            left.extend(items.iter().filter_map(window_button));
        }
        left.extend(
            items
                .iter()
                .filter(|item| item.item == TabBarItem::LeftStatus)
                .map(status),
        );
        if items
            .iter()
            .any(|item| item.item == TabBarItem::NewTabButton)
        {
            left.push(new_tab_button(&font, &colors, scale));
        }
        for item in items {
            match item.item {
                TabBarItem::RightStatus | TabBarItem::None => right.push(status(item)),
                TabBarItem::Tab { .. } => tabs.push(item),
                _ => {}
            }
        }
        if !buttons_at_left {
            right.extend(items.iter().filter_map(window_button));
        }

        let left_width: f32 = left.iter().map(measure).sum::<anyhow::Result<f32>>()?;
        let right_width: f32 = right.iter().map(measure).sum::<anyhow::Result<f32>>()?;

        // Share out the rest of the bar between the tabs
        let num_tabs = tabs.len() as f32;
        let separator_width = scale.px(1.);
        let tab_gap = scale.px(TAB_GAP);
        let tabs_width = bar_width
            - scale.px(BAR_PADDING_LEFT)
            - scale.px(BAR_PADDING_RIGHT)
            - left_width
            - right_width
            - (num_tabs - 1.).max(0.) * separator_width;
        let tab_width = ((tabs_width / num_tabs.max(1.)).floor() - 2. * tab_gap).max(0.);

        let active_idx = tabs
            .iter()
            .position(|item| matches!(item.item, TabBarItem::Tab { active: true, .. }));

        let mut row = left;
        for (i, item) in tabs.iter().enumerate() {
            if i > 0 {
                // Hidden next to the active tab, as in libadwaita
                let next_to_active = active_idx == Some(i) || active_idx == Some(i - 1);
                let bg = if next_to_active {
                    bar_bg
                } else {
                    colors.inactive_tab_edge().to_linear()
                };
                row.push(
                    Element::new(&font, ElementContent::Text(String::new()))
                        .vertical_align(VerticalAlign::Middle)
                        .item_type(UIItemType::TabBar(TabBarItem::None))
                        .min_width(Some(Dimension::Pixels(separator_width)))
                        .min_height(Some(scale.dim(SEPARATOR_HEIGHT)))
                        .colors(filled(bg, InheritableColor::Inherited)),
                );
            }
            row.push(self.gnome_tab(
                item,
                tab_width,
                tabs.len() == 1,
                &font,
                &colors,
                palette,
                &measure,
            )?);
        }

        let tabs = Element::new(
            &font,
            ElementContent::Children(vec![
                Element::new(&font, ElementContent::Children(row))
                    .vertical_align(VerticalAlign::Middle)
                    .colors(bar_colors.clone())
                    .padding(horizontal(
                        scale.dim(BAR_PADDING_LEFT),
                        Dimension::Pixels(0.),
                    )),
                Element::new(&font, ElementContent::Children(right))
                    .vertical_align(VerticalAlign::Middle)
                    .colors(bar_colors.clone())
                    .padding(horizontal(
                        Dimension::Pixels(0.),
                        scale.dim(BAR_PADDING_RIGHT),
                    ))
                    .float(Float::Right),
            ]),
        )
        .display(DisplayType::Block)
        .item_type(UIItemType::TabBar(TabBarItem::None))
        .min_width(Some(Dimension::Pixels(bar_width)))
        .min_height(Some(Dimension::Pixels(tab_bar_height)))
        .colors(bar_colors);

        let mut computed = self.compute_element(&context, &tabs)?;
        computed.translate(euclid::vec2(
            0.,
            if self.config.tab_bar_at_bottom {
                self.dimensions.pixel_height as f32
                    - (computed.bounds.height() + border.bottom.get() as f32)
            } else {
                border.top.get() as f32
            },
        ));
        Ok(computed)
    }

    fn gnome_tab(
        &self,
        item: &TabEntry,
        width: f32,
        single: bool,
        font: &Rc<LoadedFont>,
        colors: &TabBarColors,
        palette: &ColorPalette,
        measure: &dyn Fn(&Element) -> anyhow::Result<f32>,
    ) -> anyhow::Result<Element> {
        let scale = Scale(self.dimensions.dpi as f32);
        let (tab_idx, active) = match item.item {
            TabBarItem::Tab { tab_idx, active } => (tab_idx, active),
            _ => unreachable!(),
        };

        // Colors set by format-tab-title on the first cell win, as in the
        // default fancy tab bar
        let first_cell = item.title.get_cell(0);
        let title_bg = first_cell.and_then(|c| match c.attrs().background() {
            ColorAttribute::Default => None,
            col => Some(palette.resolve_bg(col).to_linear()),
        });
        let title_fg = first_cell.and_then(|c| match c.attrs().foreground() {
            ColorAttribute::Default => None,
            col => Some(palette.resolve_fg(col).to_linear()),
        });
        // Tabs without a highlight have no background of their own: the
        // bar shows through, in its focused or unfocused color
        let tab_colors = |color: config::TabBarColor, highlight: bool| {
            let bg = if highlight {
                color.bg_color.to_linear()
            } else {
                LinearRgba::TRANSPARENT
            };
            filled(
                title_bg.unwrap_or(bg),
                title_fg
                    .unwrap_or_else(|| color.fg_color.to_linear())
                    .into(),
            )
        };

        // A lone tab has no close button, as in libadwaita
        let show_close = self.config.show_close_tab_button_in_tabs && !single;
        let close_width = if show_close {
            scale.px(CLOSE_ICON) + 2. * scale.px(CLOSE_PADDING)
        } else {
            0.
        };
        let content_width = (width - 2. * scale.px(TAB_PADDING)).max(0.);

        // Center the title, but keep it clear of the close button: move it
        // left if needed, and clip it in narrow tabs. Its spans go straight
        // into the tab, to inherit the tab's colors (inheritance reaches
        // only one level down).
        let max_title_width = (content_width - close_width).max(0.);
        let mut kids = match Element::with_line(font, &item.title, palette).content {
            ElementContent::Children(spans) => spans,
            _ => unreachable!(),
        };
        // Each span gets what the spans before it left of the title width
        let mut title_width = 0.;
        for span in kids.iter_mut() {
            let room = (max_title_width - title_width).max(0.);
            *span = span
                .clone()
                .vertical_align(VerticalAlign::Middle)
                .max_width(Some(Dimension::Pixels(room)));
            title_width += measure(span)?;
        }
        if let Some(first) = kids.first_mut() {
            let centered = (content_width - title_width) / 2.;
            let left = centered.min(max_title_width - title_width).max(0.);
            first.margin = horizontal(Dimension::Pixels(left.floor()), Dimension::Pixels(0.));
        }

        if show_close {
            kids.push(
                close_button(font, colors, tab_idx, active, scale).only_on_parent_hover(!active),
            );
        }

        let tab = Element::new(font, ElementContent::Children(kids))
            .vertical_align(VerticalAlign::Middle)
            .item_type(UIItemType::TabBar(item.item.clone()))
            .margin(horizontal(scale.dim(TAB_GAP), scale.dim(TAB_GAP)))
            .padding(horizontal(scale.dim(TAB_PADDING), scale.dim(TAB_PADDING)))
            .min_width(Some(Dimension::Pixels(content_width)))
            .max_width(Some(Dimension::Pixels(width)))
            .min_height(Some(scale.dim(TAB_HEIGHT)))
            .border_corners(Some(rounded(scale.dim(TAB_RADIUS))));

        // A lone tab isn't highlighted, even on hover, as with libadwaita's
        // .single-tab
        Ok(if single {
            tab.colors(tab_colors(colors.inactive_tab(), false))
        } else if active {
            tab.colors(tab_colors(colors.active_tab(), true))
        } else {
            tab.colors(tab_colors(colors.inactive_tab(), false))
                .hover_colors(Some(tab_colors(colors.inactive_tab_hover(), true)))
        })
    }
}

fn new_tab_button(font: &Rc<LoadedFont>, colors: &TabBarColors, scale: Scale) -> Element {
    let new_tab = colors.new_tab();
    let new_tab_hover = colors.new_tab_hover();
    Element::new(
        font,
        ElementContent::Poly {
            line_width: 1,
            poly: SizedPoly {
                poly: NEW_TAB_ICON_POLY,
                width: scale.dim(NEW_TAB_ICON),
                height: scale.dim(NEW_TAB_ICON),
            },
        },
    )
    .vertical_align(VerticalAlign::Middle)
    .item_type(UIItemType::TabBar(TabBarItem::NewTabButton))
    .margin(horizontal(Dimension::Pixels(0.), scale.dim(TAB_GAP)))
    .padding(BoxDimension::new(scale.dim(NEW_TAB_PADDING)))
    .border_corners(Some(rounded(scale.dim(BUTTON_RADIUS))))
    // No background of its own but on hover, like inactive tabs
    .colors(filled(
        LinearRgba::TRANSPARENT,
        new_tab.fg_color.to_linear().into(),
    ))
    .hover_colors(Some(filled(
        new_tab_hover.bg_color.to_linear(),
        new_tab_hover.fg_color.to_linear().into(),
    )))
}

fn close_button(
    font: &Rc<LoadedFont>,
    colors: &TabBarColors,
    tab_idx: usize,
    active: bool,
    scale: Scale,
) -> Element {
    let fg = if active {
        colors.active_tab().fg_color
    } else {
        colors.inactive_tab_hover().fg_color
    }
    .to_linear();
    Element::new(
        font,
        ElementContent::Poly {
            // The same cross as the Gnome-style window close button
            line_width: scale.px(2.) as isize,
            poly: SizedPoly {
                poly: gnome::CLOSE,
                width: scale.dim(CLOSE_ICON),
                height: scale.dim(CLOSE_ICON),
            },
        },
    )
    .zindex(1)
    .vertical_align(VerticalAlign::Middle)
    .float(Float::Right)
    .item_type(UIItemType::CloseTab(tab_idx))
    .padding(BoxDimension::new(scale.dim(CLOSE_PADDING)))
    .border_corners(Some(rounded(
        scale.dim((CLOSE_ICON + 2. * CLOSE_PADDING) / 2.),
    )))
    .colors(ElementColors {
        border: BorderColor::default(),
        bg: InheritableColor::Inherited,
        text: InheritableColor::Inherited,
    })
    .hover_colors(Some(filled(fg.mul_alpha(0.1), InheritableColor::Inherited)))
}
