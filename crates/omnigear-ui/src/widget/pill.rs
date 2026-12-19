//! A rounded chip naming a device, e.g. in the device bar.

use crate::canvas::{Canvas, Fill, Stroke, TextMeasure};
use crate::element::{Draw, Element, State};
use crate::geometry::{Rect, Size};
use crate::theme::{Glyph, TextRole, Theme};

/// A fully rounded chip with an icon, a name and an optional muted detail
/// (e.g. the battery level). A selected pill is tinted with the accent.
#[derive(Debug, Clone)]
pub struct Pill<Msg> {
    face: PillFace,
    on_click: Option<Msg>,
}

impl<Msg> Pill<Msg> {
    /// Creates a pill with `glyph` and `label`.
    pub fn new(glyph: Glyph, label: impl Into<String>) -> Self {
        Self {
            face: PillFace {
                glyph,
                label: label.into(),
                detail: None,
                selected: false,
            },
            on_click: None,
        }
    }

    /// Returns the pill with a muted `detail` after the label.
    #[must_use]
    pub fn detail(mut self, detail: impl Into<String>) -> Self {
        self.face.detail = Some(detail.into());
        self
    }

    /// Returns the pill shown as selected or not.
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.face.selected = selected;
        self
    }

    /// Returns the pill sending `msg` when clicked.
    #[must_use]
    pub fn on_click(mut self, msg: Msg) -> Self {
        self.on_click = Some(msg);
        self
    }
}

impl<Msg: 'static> From<Pill<Msg>> for Element<Msg> {
    fn from(pill: Pill<Msg>) -> Self {
        let element = Self::leaf(pill.face);
        match pill.on_click {
            Some(msg) => element.on_click(msg),
            None => element,
        }
    }
}

/// What a pill paints.
#[derive(Debug, Clone)]
struct PillFace {
    glyph: Glyph,
    label: String,
    detail: Option<String>,
    selected: bool,
}

impl PillFace {
    /// Returns the widths of the label and the detail (0 without one).
    fn text_widths(&self, text: &mut dyn TextMeasure, theme: &Theme) -> (f32, f32) {
        let label = text
            .measure_text(
                &self.label,
                &theme.text_style(TextRole::Control),
                f32::INFINITY,
            )
            .width;
        let detail = self.detail.as_ref().map_or(0.0, |detail| {
            text.measure_text(detail, &theme.text_style(TextRole::Muted), f32::INFINITY)
                .width
        });
        (label, detail)
    }
}

impl Draw for PillFace {
    fn measure(&self, _available: Size, text: &mut dyn TextMeasure, theme: &Theme) -> Size {
        let metrics = &theme.metrics;
        let gap = theme.spacing.s;
        let (label, detail) = self.text_widths(text, theme);
        let detail = if detail > 0.0 { gap + detail } else { 0.0 };
        let width = 2.0 * metrics.control_padding + metrics.icon_size + gap + label + detail;
        Size::new(width, metrics.pill_height)
    }

    fn paint(&self, rect: Rect, canvas: &mut dyn Canvas, theme: &Theme, state: State) {
        let colors = &theme.colors;
        let metrics = &theme.metrics;
        let radius = rect.height / 2.0;
        let (background, border) = match (self.selected, state.hovered) {
            (true, _) => (colors.accent_subtle, colors.accent),
            (false, true) => (colors.surface_hover, colors.border),
            (false, false) => (colors.surface, colors.border),
        };
        canvas.fill_rect(rect, radius, Fill::Solid(background));
        let width = metrics.border_width;
        canvas.stroke_rect(
            rect.inset(width / 2.0, width / 2.0),
            radius,
            Stroke::solid(border, width),
        );

        let gap = theme.spacing.s;
        let (label_width, detail_width) = self.text_widths(canvas, theme);
        // Icon, label and detail from left to right, each as tall as the pill.
        let mut x = rect.x + metrics.control_padding;
        let mut next_part = |width: f32| {
            let part = Rect::new(x, rect.y, width, rect.height);
            x += width + gap;
            part
        };
        let icon_color = if self.selected {
            colors.accent
        } else {
            colors.text
        };
        let icon_rect = next_part(metrics.icon_size);
        canvas.icon(self.glyph, icon_rect, metrics.icon_size, icon_color);
        let label_rect = next_part(label_width);
        canvas.text(
            &self.label,
            label_rect,
            &theme.text_style(TextRole::Control),
        );
        if let Some(detail) = &self.detail {
            let detail_rect = next_part(detail_width);
            canvas.text(detail, detail_rect, &theme.text_style(TextRole::Muted));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::canvas::DrawCall;
    use crate::geometry::Point;
    use crate::widget::test_support::{measure, message_at, render};

    #[test]
    fn pill_paints_background_icon_label_and_detail() {
        let theme = Theme::dark();
        let pill = Pill::<u8>::new(Glyph::MOUSE, "PRO X").detail("85%");

        let (_, canvas) = render(pill, Size::new(200.0, 36.0), None);

        assert_eq!(canvas.fill_colors(), vec![theme.colors.surface]);
        assert!(
            canvas
                .calls()
                .iter()
                .any(|call| matches!(call, DrawCall::Icon { .. }))
        );
        assert_eq!(canvas.texts(), vec!["PRO X", "85%"]);
    }

    #[test]
    fn pill_selected_is_tinted_with_accent() {
        let theme = Theme::dark();
        let pill = Pill::<u8>::new(Glyph::MOUSE, "PRO X").selected(true);

        let (_, canvas) = render(pill, Size::new(200.0, 36.0), None);

        assert_eq!(canvas.fill_colors(), vec![theme.colors.accent_subtle]);
    }

    #[test]
    fn pill_click_sends_message() {
        let pill = Pill::new(Glyph::HEADSET, "Headset").on_click(5);

        let (element, _) = render(pill, Size::new(200.0, 36.0), Some(Point::new(10.0, 10.0)));

        assert_eq!(message_at(&element, Point::new(10.0, 10.0)), Some(5));
    }

    #[test]
    fn pill_detail_makes_it_wider() {
        let plain: Element<u8> = Pill::new(Glyph::MOUSE, "Mouse").into();
        let detailed: Element<u8> = Pill::new(Glyph::MOUSE, "Mouse").detail("85%").into();

        assert!(measure(&detailed).width > measure(&plain).width);
    }
}
