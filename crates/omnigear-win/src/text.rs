//! Text with DirectWrite: font selection, measuring and a cache of formats.

use std::collections::HashMap;

use omnigear_ui::canvas::{FontWeight, TextAlign, TextStyle};
use omnigear_ui::theme::Fonts;
use omnigear_ui::{Size, TextMeasure};
use windows::Win32::Graphics::DirectWrite::{
    DWRITE_FACTORY_TYPE_SHARED, DWRITE_FONT_STRETCH_NORMAL, DWRITE_FONT_STYLE_NORMAL,
    DWRITE_FONT_WEIGHT, DWRITE_FONT_WEIGHT_BOLD, DWRITE_FONT_WEIGHT_REGULAR,
    DWRITE_FONT_WEIGHT_SEMI_BOLD, DWRITE_PARAGRAPH_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT,
    DWRITE_TEXT_ALIGNMENT_CENTER, DWRITE_TEXT_ALIGNMENT_LEADING, DWRITE_TEXT_ALIGNMENT_TRAILING,
    DWRITE_TEXT_METRICS, DWriteCreateFactory, IDWriteFactory, IDWriteFontCollection,
    IDWriteTextFormat, IDWriteTextLayout,
};
use windows::core::{BOOL, HSTRING, w};

use crate::Error;

/// Largest width or height handed to DirectWrite; it rejects infinity.
const MAX_EXTENT: f32 = 100_000.0;

/// Which font family a format uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Family {
    /// The text font.
    Text,
    /// The icon font.
    Icon,
}

/// The DirectWrite factory, the chosen font families and the text formats
/// created so far.
pub(crate) struct TextSystem {
    factory: IDWriteFactory,
    text_family: HSTRING,
    icon_family: HSTRING,
    formats: HashMap<FormatKey, IDWriteTextFormat>,
}

impl TextSystem {
    /// Creates the factory and picks the first installed family of each
    /// list in `fonts`.
    pub(crate) fn new(fonts: &Fonts) -> Result<Self, Error> {
        // SAFETY: plain factory creation; the result is a reference-counted
        // COM pointer owned by `factory`.
        let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
        let mut collection = None;
        // SAFETY: `collection` is a valid place for the out pointer.
        unsafe { factory.GetSystemFontCollection(&raw mut collection, false)? };
        let text_family = first_installed(collection.as_ref(), fonts.text);
        let icon_family = first_installed(collection.as_ref(), fonts.icon);
        Ok(Self {
            factory,
            text_family,
            icon_family,
            formats: HashMap::new(),
        })
    }

    /// Returns a layout of `text` in `style`, `max_width` wide and
    /// `max_height` high, centred vertically.
    pub(crate) fn layout(
        &mut self,
        text: &str,
        family: Family,
        style: &TextStyle,
        max_width: f32,
        max_height: f32,
    ) -> Result<IDWriteTextLayout, Error> {
        let format = self.format(family, style)?;
        let wide: Vec<u16> = text.encode_utf16().collect();
        // SAFETY: `wide` and `format` are valid for the duration of the call;
        // the layout copies the text.
        let layout = unsafe {
            self.factory.CreateTextLayout(
                &wide,
                &format,
                max_width.clamp(0.0, MAX_EXTENT),
                max_height.clamp(0.0, MAX_EXTENT),
            )?
        };
        Ok(layout)
    }

    /// Returns the format for `family` and `style`, creating it once.
    fn format(&mut self, family: Family, style: &TextStyle) -> Result<IDWriteTextFormat, Error> {
        let key = FormatKey {
            family,
            size_bits: style.size.to_bits(),
            weight: style.weight,
            align: style.align,
        };
        if let Some(format) = self.formats.get(&key) {
            return Ok(format.clone());
        }
        let name = match family {
            Family::Text => &self.text_family,
            Family::Icon => &self.icon_family,
        };
        // SAFETY: the name and locale are valid wide strings that outlive
        // the call; no font collection means the system collection.
        let format = unsafe {
            self.factory.CreateTextFormat(
                name,
                None,
                font_weight(style.weight),
                DWRITE_FONT_STYLE_NORMAL,
                DWRITE_FONT_STRETCH_NORMAL,
                style.size,
                w!("en-us"),
            )?
        };
        // SAFETY: setting a valid enum value on a format we own.
        unsafe { format.SetTextAlignment(text_alignment(style.align))? };
        // SAFETY: as above.
        unsafe { format.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER)? };
        self.formats.insert(key, format.clone());
        Ok(format)
    }
}

impl TextMeasure for TextSystem {
    fn measure_text(&mut self, text: &str, style: &TextStyle, max_width: f32) -> Size {
        // Measuring cannot report errors; a failure measures as empty, and
        // the same failure shows up (and is skipped) when drawing.
        let Ok(layout) = self.layout(text, Family::Text, style, max_width, MAX_EXTENT) else {
            return Size::ZERO;
        };
        let mut metrics = DWRITE_TEXT_METRICS::default();
        // SAFETY: `metrics` is a valid place for the result.
        if unsafe { layout.GetMetrics(&raw mut metrics) }.is_err() {
            return Size::ZERO;
        }
        Size::new(metrics.width.ceil(), metrics.height.ceil())
    }
}

/// Key of the format cache. The size is stored as bits because `f32` is
/// not `Eq`; equal sizes have equal bits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct FormatKey {
    family: Family,
    size_bits: u32,
    weight: FontWeight,
    align: TextAlign,
}

/// Returns the first family of `names` that is installed, or the last one
/// (the most widely available) if none is found.
fn first_installed(collection: Option<&IDWriteFontCollection>, names: &[&str]) -> HSTRING {
    let installed = names.iter().find(|name| {
        let Some(collection) = collection else {
            return false;
        };
        let mut index = 0;
        let mut exists = BOOL(0);
        // SAFETY: the name is a valid wide string and both out pointers are
        // valid places for the results.
        let found = unsafe {
            collection.FindFamilyName(&HSTRING::from(**name), &raw mut index, &raw mut exists)
        };
        found.is_ok() && exists.as_bool()
    });
    HSTRING::from(installed.or(names.last()).copied().unwrap_or_default())
}

fn font_weight(weight: FontWeight) -> DWRITE_FONT_WEIGHT {
    match weight {
        FontWeight::Regular => DWRITE_FONT_WEIGHT_REGULAR,
        FontWeight::Semibold => DWRITE_FONT_WEIGHT_SEMI_BOLD,
        FontWeight::Bold => DWRITE_FONT_WEIGHT_BOLD,
    }
}

fn text_alignment(align: TextAlign) -> DWRITE_TEXT_ALIGNMENT {
    match align {
        TextAlign::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
        TextAlign::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
        TextAlign::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
    }
}
