#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Orientation {
    Upright,
    Mirrored,
    HalfTurn,
    Flipped,

    Transposed,
    QuarterClockwise,

    Transversed,
    QuarterAnticlockwise,
}

impl Orientation {
    const fn from_value(value: u16) -> Option<Self> {
        match value {
            1 => Some(Self::Upright),
            2 => Some(Self::Mirrored),
            3 => Some(Self::HalfTurn),
            4 => Some(Self::Flipped),
            5 => Some(Self::Transposed),
            6 => Some(Self::QuarterClockwise),
            7 => Some(Self::Transversed),
            8 => Some(Self::QuarterAnticlockwise),
            _ => None,
        }
    }

    #[must_use]
    pub(crate) const fn sideways(self) -> bool {
        match self {
            Self::Upright | Self::Mirrored | Self::HalfTurn | Self::Flipped => false,
            Self::Transposed
            | Self::QuarterClockwise
            | Self::Transversed
            | Self::QuarterAnticlockwise => true,
        }
    }

    #[must_use]
    pub(crate) const fn unit_matrix(self) -> [f32; 6] {
        match self {
            Self::Upright => [1.0, 0.0, 0.0, 1.0, 0.0, 0.0],
            Self::Mirrored => [-1.0, 0.0, 0.0, 1.0, 1.0, 0.0],
            Self::HalfTurn => [-1.0, 0.0, 0.0, -1.0, 1.0, 1.0],
            Self::Flipped => [1.0, 0.0, 0.0, -1.0, 0.0, 1.0],
            Self::Transposed => [0.0, -1.0, -1.0, 0.0, 1.0, 1.0],
            Self::QuarterClockwise => [0.0, -1.0, 1.0, 0.0, 0.0, 1.0],
            Self::Transversed => [0.0, 1.0, 1.0, 0.0, 0.0, 0.0],
            Self::QuarterAnticlockwise => [0.0, 1.0, -1.0, 0.0, 1.0, 0.0],
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ExifTurn {
    Stated(Orientation),

    NotStated,

    Unreadable,
}

const EXIF_PREFIX: &[u8] = b"Exif\0\0";

const ORIENTATION_TAG: u16 = 0x0112;

#[must_use]
pub(super) fn from_app1(data: &[u8]) -> Option<ExifTurn> {
    data.strip_prefix(EXIF_PREFIX).map(read_tiff)
}

#[must_use]
pub(super) fn from_chunk(payload: &[u8]) -> ExifTurn {
    read_tiff(payload.strip_prefix(EXIF_PREFIX).unwrap_or(payload))
}

fn read_tiff(tiff: &[u8]) -> ExifTurn {
    read_entries(tiff).unwrap_or(ExifTurn::Unreadable)
}

fn read_entries(tiff: &[u8]) -> Option<ExifTurn> {
    let little = match tiff.get(..4)? {
        b"II*\0" => true,
        b"MM\0*" => false,
        _ => return None,
    };
    let short = |at: usize| -> Option<u16> {
        let field = tiff.get(at..at.checked_add(2)?)?.try_into().ok()?;
        Some(if little {
            u16::from_le_bytes(field)
        } else {
            u16::from_be_bytes(field)
        })
    };
    let long = |at: usize| -> Option<u32> {
        let field = tiff.get(at..at.checked_add(4)?)?.try_into().ok()?;
        Some(if little {
            u32::from_le_bytes(field)
        } else {
            u32::from_be_bytes(field)
        })
    };
    let directory = usize::try_from(long(4)?).ok()?;
    let count = usize::from(short(directory)?);
    let mut stated = None;
    for index in 0..count {
        let entry = directory
            .checked_add(2)?
            .checked_add(index.checked_mul(12)?)?;

        tiff.get(entry..entry.checked_add(12)?)?;
        if short(entry)? != ORIENTATION_TAG {
            continue;
        }

        if stated.is_some()
            || short(entry.checked_add(2)?)? != 3
            || long(entry.checked_add(4)?)? != 1
        {
            return None;
        }
        stated = Some(Orientation::from_value(short(entry.checked_add(8)?)?)?);
    }
    Some(stated.map_or(ExifTurn::NotStated, ExifTurn::Stated))
}
