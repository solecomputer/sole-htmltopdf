use super::units::FlowBand;
use crate::contracts::{Length, Rgb};

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct CellShade {
    pub(crate) left: Length,
    pub(crate) width: Length,
    pub(crate) colour: Rgb,
}

impl CellShade {
    pub(crate) fn spanning(self, top: Length, height: Length) -> FlowBand {
        FlowBand {
            top,
            height,
            left: self.left,
            width: self.width,
            colour: self.colour,
        }
    }
}
