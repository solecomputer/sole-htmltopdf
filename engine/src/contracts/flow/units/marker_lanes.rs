use super::{FlowFragment, FlowImage, FlowLink, FlowUnits};
use crate::contracts::{Error, Length};

impl FlowUnits {
    pub(crate) fn prefix_marker(
        &mut self,
        index: usize,
        mut marker: Vec<FlowFragment>,
    ) -> Result<(), Error> {
        let Some(unit) = self.units.get_mut(index) else {
            return Ok(());
        };
        let baseline = unit.fragments.first().map(|fragment| fragment.y);
        for fragment in &mut marker {
            fragment.y = match baseline {
                Some(y) => y,
                None => Length::try_new(unit.top.get() + fragment.y.get(), "list marker")?,
            };
        }
        marker.append(&mut unit.fragments);
        unit.fragments = marker;
        Ok(())
    }

    pub(crate) fn marker_foot(&self, index: usize) -> Result<Length, Error> {
        let unit = self.units.get(index).ok_or(Error::InvariantBroken {
            context: "a list marker's first unit is missing",
        })?;
        Ok(unit.baseline.unwrap_or(unit.top))
    }

    pub(crate) fn prefix_marker_picture(
        &mut self,
        index: usize,
        image: FlowImage,
        link: Option<FlowLink>,
    ) -> Result<(), Error> {
        let unit = self.units.get_mut(index).ok_or(Error::InvariantBroken {
            context: "a list marker's first unit is missing",
        })?;
        unit.images.push(image);
        unit.links.extend(link);
        Ok(())
    }
}
