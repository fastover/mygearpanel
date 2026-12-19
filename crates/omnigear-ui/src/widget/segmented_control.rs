//! A row of mutually exclusive options, e.g. DPI steps.

use crate::canvas::{Canvas, Fill, TextAlign, TextMeasure, TextStyle};
use crate::element::{Draw, Element, Length, State};
use crate::geometry::{Rect, Size};
use crate::theme::{Space, TextRole, Theme};
use crate::widget::{Surface, SurfaceTone};

/// Options side by side in one track; exactly one is selected.
///
/// Segments share the width equally. Clicking a segment sends its message;
/// the app then shows the new selection.
#[derive(Debug, Clone)]
pub struct SegmentedControl<Msg> {
    options: Vec<(String, Msg)>,
    selected: usize,
}

impl<Msg> SegmentedControl<Msg> {
    /// Creates a control with `options` (label and message each), with
    /// option `selected` (an index into `options`) selected.
    pub fn new(options: impl IntoIterator<Item = (String, Msg)>, selected: usize) -> Self {
        Self {
            options: options.into_iter().collect(),
            selected,
        }
    }
}

impl<Msg: 'static> From<SegmentedControl<Msg>> for Element<Msg> {
    fn from(control: SegmentedControl<Msg>) -> Self {
        let selected = control.selected;
        let segments = control
            .options
            .into_iter()
            .enumerate()
            .map(|(index, (label, msg))| {
                Self::leaf(Segment {
                    label,
                    selected: index == selected,
                })
                .width(Length::Fill)
                .on_click(msg)
            })
            .collect();
        Self::row(segments)
            .padding(Space::Xs, Space::Xs)
            .spacing(Space::Xs)
            .background(Surface::new(SurfaceTone::Control))
    }
}

/// One option of a [`SegmentedControl`].
#[derive(Debug, Clone)]
struct Segment {
    label: String,
    selected: bool,
}

impl Segment {
    fn text_style(&self, theme: &Theme) -> TextStyle {
        let (role, color) = if self.selected {
            (TextRole::ControlSelected, theme.colors.text_on_accent)
        } else {
            (TextRole::Control, theme.colors.text)
        };
        TextStyle {
            color,
            ..theme.text_style(role).aligned(TextAlign::Center)
        }
    }
}

impl Draw for Segment {
    fn measure(&self, _available: Size, text: &mut dyn TextMeasure, theme: &Theme) -> Size {
        let label = text.measure_text(&self.label, &self.text_style(theme), f32::INFINITY);
        let metrics = &theme.metrics;
        // Two borders and the track padding fit around the segment within
        // the height of other controls.
        let height = metrics.control_height - 2.0 * theme.spacing.xs;
        Size::new(label.width + 2.0 * metrics.control_padding, height)
    }

    fn paint(&self, rect: Rect, canvas: &mut dyn Canvas, theme: &Theme, state: State) {
        let colors = &theme.colors;
        let background = match (self.selected, state.hovered || state.pressed) {
            (true, _) => Some(colors.accent),
            (false, true) => Some(colors.control_hover),
            (false, false) => None,
        };
        if let Some(color) = background {
            canvas.fill_rect(rect, theme.radii.small, Fill::Solid(color));
        }
        canvas.text(&self.label, rect, &self.text_style(theme));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::geometry::Point;
    use crate::widget::test_support::{message_at, render};

    fn dpi_control() -> SegmentedControl<u32> {
        SegmentedControl::new([400, 800, 1600, 3200].map(|dpi| (dpi.to_string(), dpi)), 2)
    }

    #[test]
    fn segmented_control_fills_only_selected_segment_with_accent() {
        let theme = Theme::dark();

        let (_, canvas) = render(dpi_control(), Size::new(400.0, 32.0), None);

        assert_eq!(
            canvas.fill_colors(),
            vec![theme.colors.control_pressed, theme.colors.accent]
        );
        assert_eq!(canvas.texts(), vec!["400", "800", "1600", "3200"]);
    }

    #[test]
    fn segmented_control_segments_share_width_equally() {
        let (element, _) = render(dpi_control(), Size::new(400.0, 32.0), None);

        let widths: Vec<f32> = element.children().iter().map(|s| s.rect().width).collect();

        assert!(
            widths
                .windows(2)
                .all(|pair| (pair[0] - pair[1]).abs() < 0.01),
            "{widths:?}"
        );
    }

    #[test]
    fn segmented_control_click_sends_message_of_segment() {
        let (element, _) = render(dpi_control(), Size::new(400.0, 32.0), None);
        let last = element.children()[3].rect().center();

        assert_eq!(message_at(&element, last), Some(3200));
        assert_eq!(message_at(&element, Point::new(1.0, 1.0)), None);
    }
}
