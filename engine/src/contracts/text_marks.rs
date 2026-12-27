use super::{Display, FontSize, Rgb};
use crate::Length;

const SUPERSCRIPT_RAISE: f32 = 0.33;

const MIDDLE_ABOVE_BASELINE: f32 = 0.25;

const SUBSCRIPT_DROP: f32 = 0.2;

const LINE_THICKNESS: f32 = 0.05;

const UNDERLINE_BELOW: f32 = 0.1;

const STRIKE_ABOVE: f32 = 0.28;

const OVERLINE_ABOVE: f32 = 0.9;

const MIN_PATTERN_UNIT: f32 = 0.1;

const MAX_PATTERN_SEGMENTS: usize = 1 << 20;

const WAVELENGTH_UNITS: f32 = 6.0;

const AMPLITUDE_UNITS: f32 = 2.0;

const MAX_WAVE_HALF_WAVES: f32 = 16_384.0;

const HIGHLIGHT_ABOVE: f32 = 0.9;

const HIGHLIGHT_BELOW: f32 = 0.25;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct DecorationLines {
    pub(crate) underline: bool,
    pub(crate) line_through: bool,
    pub(crate) overline: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) enum DecorationStyle {
    #[default]
    Solid,

    Double,

    Dotted,

    Dashed,

    Wavy,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum BandStyle {
    Solid,
    Double,
    Dotted,
    Dashed,
}

impl DecorationStyle {
    fn band(self) -> Option<BandStyle> {
        match self {
            Self::Solid => Some(BandStyle::Solid),
            Self::Double => Some(BandStyle::Double),
            Self::Dotted => Some(BandStyle::Dotted),
            Self::Dashed => Some(BandStyle::Dashed),
            Self::Wavy => None,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct LineStyle {
    pub(crate) colour: Rgb,
    pub(crate) style: DecorationStyle,
    pub(crate) thickness: Option<Length>,

    pub(crate) underline_offset: Option<Length>,
}

impl LineStyle {
    fn faded(self, fade: super::Fade) -> Self {
        Self {
            colour: fade.ink(self.colour),
            ..self
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(crate) enum VerticalAlign {
    #[default]
    Baseline,
    Sub,
    Super,

    Raise(crate::contracts::Spacing),

    RaisePercent(f32),

    Top,
    Middle,
    Bottom,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub(crate) struct TextMarks {
    lines: Option<Box<Lines>>,

    pub(crate) highlight: Option<Rgb>,

    pub(crate) raise: f32,

    pub(crate) middle: Option<f32>,

    shape: Option<MarkerShape>,

    hidden: bool,

    opacity: super::Opacity,

    pub(crate) tracking: super::Tracking,

    pub(crate) shadow: Option<TextShadow>,
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
struct Lines {
    underline: Option<LineStyle>,
    overline: Option<LineStyle>,
    line_through: Option<LineStyle>,
}

impl TextMarks {
    fn lines(&self) -> Lines {
        self.lines.as_deref().copied().unwrap_or_default()
    }

    fn drawn_lines(&self) -> Lines {
        if self.hidden {
            Lines::default()
        } else {
            self.lines()
        }
    }

    #[must_use]
    #[allow(
        clippy::too_many_arguments,
        reason = "each argument is one fact the cascade has already settled for this element; a bundle would be a struct built only to be taken apart here"
    )]
    pub(crate) fn of_child(
        &self,
        drawn: DecorationLines,
        style: LineStyle,
        highlight: Option<Rgb>,
        align: VerticalAlign,
        display: Display,
        parent_size: FontSize,
        own_size: FontSize,
        line_height: crate::contracts::Spacing,
        paints: bool,
        tracking: super::Tracking,
        fade: super::Fade,
        step: super::Fade,
    ) -> Self {
        let style = LineStyle {
            colour: fade.ink(style.colour),
            ..style
        };
        let highlight = highlight.map(|colour| fade.ink(colour));
        let own = match align {
            VerticalAlign::Baseline
            | VerticalAlign::Top
            | VerticalAlign::Middle
            | VerticalAlign::Bottom => 0.0,
            VerticalAlign::Sub => -SUBSCRIPT_DROP * parent_size.get(),
            VerticalAlign::Super => SUPERSCRIPT_RAISE * parent_size.get(),

            VerticalAlign::Raise(spacing) => spacing
                .resolve(own_size)
                .map_or(0.0, super::measure::Length::get),
            VerticalAlign::RaisePercent(percent) => {
                percent
                    * line_height
                        .resolve(own_size)
                        .map_or(0.0, super::measure::Length::get)
            }
        };
        let inherited = self.lines();
        let inherited = Lines {
            underline: inherited.underline.map(|line| line.faded(step)),
            overline: inherited.overline.map(|line| line.faded(step)),
            line_through: inherited.line_through.map(|line| line.faded(step)),
        };
        let lines = Lines {
            underline: if drawn.underline {
                Some(style)
            } else {
                inherited.underline
            },
            overline: if drawn.overline {
                Some(style)
            } else {
                inherited.overline
            },
            line_through: if drawn.line_through {
                Some(style)
            } else {
                inherited.line_through
            },
        };
        Self {
            lines: (lines != Lines::default()).then(|| Box::new(lines)),
            shape: None,
            middle: (display == Display::Inline && align == VerticalAlign::Middle)
                .then(|| MIDDLE_ABOVE_BASELINE * parent_size.get()),

            highlight: highlight
                .filter(|_| paints)
                .or(self.highlight.filter(|_| display == Display::Inline)),
            hidden: !paints,
            opacity: fade.weight(),
            tracking,
            shadow: None,
            raise: if display == Display::Inline {
                self.raise + own
            } else {
                0.0
            },
        }
    }

    #[must_use]
    pub(crate) fn marker(shape: Option<MarkerShape>) -> Self {
        Self {
            shape,
            ..Self::default()
        }
    }

    #[must_use]
    pub(crate) const fn opacity(&self) -> super::Opacity {
        self.opacity
    }

    #[must_use]
    pub(crate) const fn paints(&self) -> bool {
        !self.hidden
    }

    #[must_use]
    pub(crate) fn hidden_if(mut self, hidden: bool) -> Self {
        self.hidden = hidden;
        self
    }

    #[must_use]
    pub(crate) fn draws_a_shape(&self) -> bool {
        self.shape.is_some()
    }

    #[must_use]
    pub(crate) fn rules(&self, width: f32, closing: Option<(&Self, f32)>) -> Option<TextRules> {
        let short = closing.map_or(width, |(_, space)| width - space);
        let length = |continues: bool| if continues { width } else { short };
        let lines = self.lines();

        let other_lines = closing.map(|(other, _)| other.drawn_lines());
        let underline = stretch(
            lines.underline,
            length(other_lines.is_none_or(|other| other.underline.is_some())),
        );
        let overline = stretch(
            lines.overline,
            length(other_lines.is_none_or(|other| other.overline.is_some())),
        );
        let line_through = stretch(
            lines.line_through,
            length(other_lines.is_none_or(|other| other.line_through.is_some())),
        );
        let highlight = stretch(
            self.highlight,
            length(closing.is_none_or(|(other, _)| other.highlight == self.highlight)),
        );
        let shape = self.shape.map(|shape| (shape, width));

        let shadow = self.shadow.filter(|_| !self.hidden);
        (underline.is_some()
            || overline.is_some()
            || line_through.is_some()
            || highlight.is_some()
            || shape.is_some()
            || shadow.is_some())
        .then_some(TextRules {
            shadow,
            underline,
            overline,
            line_through,
            highlight,
            shape,
        })
    }
}

fn stretch<T>(value: Option<T>, length: f32) -> Option<(T, f32)> {
    value.filter(|_| length > 0.0).map(|value| (value, length))
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TextShadow {
    pub(crate) dx: f32,

    pub(crate) dy: f32,
    pub(crate) colour: Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum ShadowInk {
    Current,
    Opaque(Rgb),

    Translucent { colour: Rgb, alpha: f32 },
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct TextShadowSpec {
    pub(crate) dx: crate::contracts::Spacing,
    pub(crate) dy: crate::contracts::Spacing,
    pub(crate) ink: ShadowInk,
}

#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TextRules {
    shadow: Option<TextShadow>,
    underline: Option<(LineStyle, f32)>,
    overline: Option<(LineStyle, f32)>,
    line_through: Option<(LineStyle, f32)>,
    highlight: Option<(Rgb, f32)>,
    shape: Option<(MarkerShape, f32)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum MarkerShape {
    Square,
    Circle,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Strip {
    pub(crate) below_baseline: f32,
    pub(crate) height: f32,
    pub(crate) width: f32,
    pub(crate) offset: f32,
    pub(crate) colour: Rgb,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mark {
    Band(Strip),
    Wave(Wave),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Wave {
    pub(crate) width: f32,
    pub(crate) centre: f32,
    pub(crate) amplitude: f32,
    pub(crate) wavelength: f32,
    pub(crate) thickness: f32,
    pub(crate) colour: Rgb,
}

impl TextRules {
    #[must_use]
    pub(crate) fn shape(&self) -> Option<(MarkerShape, f32)> {
        self.shape
    }

    #[must_use]
    pub(crate) fn shadow(&self) -> Option<TextShadow> {
        self.shadow
    }

    #[must_use]
    pub(crate) fn behind(&self, size: f32) -> Option<Strip> {
        self.highlight.map(|(colour, width)| Strip {
            below_baseline: -HIGHLIGHT_ABOVE * size,
            height: (HIGHLIGHT_ABOVE + HIGHLIGHT_BELOW) * size,
            width,
            offset: 0.0,
            colour,
        })
    }

    pub(crate) fn marks(&self, size: f32) -> impl Iterator<Item = Mark> {
        [
            (self.overline, -OVERLINE_ABOVE, [0.0, -2.0], -0.5, false),
            (self.underline, UNDERLINE_BELOW, [0.0, 2.0], 0.5, true),
            (self.line_through, -STRIKE_ABOVE, [-1.0, 1.0], 0.0, false),
        ]
        .into_iter()
        .filter_map(move |(line, centre, rows, lift, underline)| {
            line.map(|(style, width)| {
                let centre = match style.underline_offset {
                    Some(offset) if underline => {
                        offset.get()
                            + style.thickness.map_or(LINE_THICKNESS * size, Length::get) / 2.0
                    }
                    Some(_) | None => centre * size,
                };
                line_marks(style, width, centre, rows, lift, size)
            })
        })
        .flatten()
    }
}

fn line_marks(
    style: LineStyle,
    width: f32,
    centre: f32,
    rows: [f32; 2],
    lift: f32,
    size: f32,
) -> Vec<Mark> {
    match style.style.band() {
        Some(band) => line_strips(band, style, width, centre, rows, size)
            .into_iter()
            .map(Mark::Band)
            .collect(),
        None => wave(style, width, centre, lift, size)
            .map_or_else(Vec::new, |wave| vec![Mark::Wave(wave)]),
    }
}

fn wave(style: LineStyle, width: f32, centre: f32, lift: f32, size: f32) -> Option<Wave> {
    let thickness = style.thickness.map_or(LINE_THICKNESS * size, Length::get);
    if !(thickness > 0.0 && width > 0.0) {
        return None;
    }
    let unit = thickness.max(MIN_PATTERN_UNIT);
    let amplitude = AMPLITUDE_UNITS * unit;

    let wavelength = (WAVELENGTH_UNITS * unit).max(2.0 * width / (MAX_WAVE_HALF_WAVES - 1.0));
    Some(Wave {
        width,
        centre: centre + lift * amplitude,
        amplitude,
        wavelength,
        thickness,
        colour: style.colour,
    })
}

fn line_strips(
    band: BandStyle,
    style: LineStyle,
    width: f32,
    centre: f32,
    rows: [f32; 2],
    size: f32,
) -> Vec<Strip> {
    let height = style.thickness.map_or(LINE_THICKNESS * size, Length::get);
    if !(height > 0.0 && width > 0.0) {
        return Vec::new();
    }
    let top = centre - height / 2.0;
    let tops: Vec<f32> = match band {
        BandStyle::Double => rows.iter().map(|row| top + row * height).collect(),
        BandStyle::Solid | BandStyle::Dotted | BandStyle::Dashed => vec![top],
    };
    let unit = height.max(MIN_PATTERN_UNIT);
    let runs: Vec<(f32, f32)> = match band {
        BandStyle::Solid | BandStyle::Double => vec![(0.0, width)],
        BandStyle::Dotted => dashes(width, unit, 2.0 * unit).collect(),
        BandStyle::Dashed => dashes(width, 3.0 * unit, 5.0 * unit).collect(),
    };
    tops.into_iter()
        .flat_map(|below_baseline| {
            runs.iter().map(move |&(offset, length)| Strip {
                below_baseline,
                height,
                width: length,
                offset,
                colour: style.colour,
            })
        })
        .collect()
}

fn dashes(width: f32, dash: f32, pitch: f32) -> impl Iterator<Item = (f32, f32)> {
    (0..MAX_PATTERN_SEGMENTS)
        .scan(0.0_f32, move |start, _| {
            let here = *start;
            *start += pitch;
            Some(here)
        })
        .take_while(move |&start| start < width)
        .map(move |start| (start, dash.min(width - start)))
}
