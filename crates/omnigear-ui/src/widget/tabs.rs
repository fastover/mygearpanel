//! Tabs with an underline under the selected one.

use crate::canvas::{Canvas, Stroke, TextAlign, TextMeasure, TextStyle};
use crate::element::{Draw, Element, State};
use crate::geometry::{Point, Rect, Size};
use crate::theme::{Space, TextRole, Theme};

/// A row of page names; the selected one is bold and underlined in the
/// accent color, above a thin line across the whole row.
#[derive(Debug, Clone)]
pub struct Tabs<Msg> {
    tabs: Vec<(String, Msg)>,
    selected: usize,
}

impl<Msg> Tabs<Msg> {
    /// Creates tabs from `tabs` (label and message each), with tab
    /// `selected` (an index into `tabs`) selected.
    pub fn new(tabs: impl IntoIterator<Item = (String, Msg)>, selected: usize) -> Self {
        Self {
            tabs: tabs.into_iter().collect(),
            selected,
        }
    }
}

impl<Msg: 'static> From<Tabs<Msg>> for Element<Msg> {
    fn from(tabs: Tabs<Msg>) -> Self {
        let selected = tabs.selected;
        let children = tabs
            .tabs
            .into_iter()
            .enumerate()
            .map(|(index, (label, msg))| {
                Self::leaf(Tab {
                    label,
                    selected: index == selected,
                })
                .on_click(msg)
            })
            .collect();
        Self::row(children).spacing(Space::Xl).background(Baseline)
    }
}

/// One tab of [`Tabs`].
#[derive(Debug, Clone)]
struct Tab {
    label: String,
    selected: bool,
}

impl Tab {
    fn text_style(&self, theme: &Theme, state: State) -> TextStyle {
        let (role, color) = match (self.selected, state.hovered) {
            (true, _) => (TextRole::ControlSelected, theme.colors.text),
            (false, true) => (TextRole::Control, theme.colors.text),
            (false, false) => (TextRole::Control, theme.colors.text_muted),
        };
        TextStyle {
            color,
            ..theme.text_style(role).aligned(TextAlign::Center)
        }
    }
}

impl Draw for Tab {
    fn measure(&self, _available: Size, text: &mut dyn TextMeasure, theme: &Theme) -> Size {
        // Measured bold, so the width does not change when selected.
        let style = Self {
            selected: true,
            ..self.clone()
        }
        .text_style(theme, State::default());
        let label = text.measure_text(&self.label, &style, f32::INFINITY);
        Size::new(
            label.width,
            theme.metrics.control_height + theme.metrics.underline_width,
        )
    }

    fn paint(&self, rect: Rect, canvas: &mut dyn Canvas, theme: &Theme, state: State) {
        let underline = theme.metrics.underline_width;
        let (label_rect, _) = rect.split_top(rect.height - underline);
        canvas.text(&self.label, label_rect, &self.text_style(theme, state));
        if self.selected {
            let y = rect.bottom() - underline / 2.0;
            canvas.line(
                Point::new(rect.x + underline, y),
                Point::new(rect.right() - underline, y),
                Stroke::solid(theme.colors.accent, underline).rounded(),
            );
        }
    }
}

/// The thin line under all tabs.
#[derive(Debug, Clone, Copy)]
struct Baseline;

impl Draw for Baseline {
    fn paint(&self, rect: Rect, canvas: &mut dyn Canvas, theme: &Theme, _state: State) {
        let width = theme.metrics.border_width;
        let y = rect.bottom() - width / 2.0;
        canvas.line(
            Point::new(rect.x, y),
            Point::new(rect.right(), y),
            Stroke::solid(theme.colors.border, width),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::DrawCall;
    use crate::widget::test_support::{message_at, render};

    fn tabs() -> Tabs<u8> {
        Tabs::new(
            [("Overview", 0), ("Lighting", 1), ("Buttons", 2)].map(|(l, m)| (l.to_owned(), m)),
            1,
        )
    }

    #[test]
    fn tabs_underline_only_selected_tab_in_accent() {
        let theme = Theme::dark();

        let (element, canvas) = render(tabs(), Size::new(400.0, 40.0), None);

        let accent_lines: Vec<&DrawCall> = canvas
            .calls()
            .iter()
            .filter(|call| {
                matches!(call, DrawCall::Line { stroke, .. } if stroke.color == theme.colors.accent)
            })
            .collect();
        assert_eq!(accent_lines.len(), 1);
        let DrawCall::Line { from, .. } = accent_lines[0] else {
            unreachable!()
        };
        let selected = element.children()[1].rect();
        assert!(from.x >= selected.x && from.x < selected.right());
        assert_eq!(canvas.texts(), vec!["Overview", "Lighting", "Buttons"]);
    }

    #[test]
    fn tabs_click_sends_message_of_tab() {
        let (element, _) = render(tabs(), Size::new(400.0, 40.0), None);
        let third = element.children()[2].rect().center();

        assert_eq!(message_at(&element, third), Some(2));
    }
}
