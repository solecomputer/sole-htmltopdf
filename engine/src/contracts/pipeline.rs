#[derive(Debug)]
pub(crate) struct AcquiredBody {
    pub(crate) bytes: Vec<u8>,
    pub(crate) origin: String,
}

#[derive(Debug)]
pub(crate) struct LinkedStylesheets {
    pub(crate) slots: Vec<Option<super::AuthorSheet>>,
}

#[derive(Debug)]
pub(crate) struct CascadedBody {
    pub(crate) styled: super::StyledTree,

    pub(crate) supplied_furniture: super::PageFurniture,
    pub(crate) warnings: Vec<super::Warning>,
    pub(crate) supplied_warnings: Vec<super::Warning>,
    pub(crate) link_refusals: super::LinkRefusals,
}

#[derive(Debug)]
pub(crate) struct BandSettings<'a> {
    pub(crate) max_input_bytes: usize,
    pub(crate) max_nodes: usize,
    pub(crate) max_depth: usize,
    pub(crate) encoding: Option<crate::encoding::Encoding>,
    pub(crate) colours: super::Colours,
    pub(crate) header_html: Option<&'a super::BandSource>,
    pub(crate) footer_html: Option<&'a super::BandSource>,
    pub(crate) media: super::MediaEnvironment,
    pub(crate) internal_links: crate::contracts::InternalLinks,
    pub(crate) column_gaps: crate::contracts::PercentColumnGaps,
    pub(crate) box_widths: crate::contracts::BoxWidthRules,
    pub(crate) presentational_hints: crate::contracts::PresentationalHintRules,
    pub(crate) modern_sheet: crate::contracts::ModernSheetRules,
    pub(crate) table_height: crate::contracts::TableHeightRules,
}

#[derive(Debug)]
pub(crate) struct PreparedLayout {
    pub(crate) fragments: super::FragmentTree,

    pub(crate) fragment_sources: crate::fragments::FragmentSources,
    pub(crate) intent: super::RenderingIntent,
    pub(crate) furniture: super::PageFurniture,
    pub(crate) assets: super::Assets,
}

pub(crate) trait BodyPreparation {
    #[must_use = "body preparation failure must be handled"]
    fn prepare(
        &self,
        styled: super::StyledTree,
        image_base: Option<&std::path::Path>,
        host: &impl super::RenderHost,
        resources: BodyResources<'_>,
        warnings: &mut Vec<super::Warning>,
    ) -> Result<PreparedLayout, super::Error>;
}

#[derive(Debug)]
pub(crate) enum BodyResources<'a> {
    Isolated,
    Shared {
        fonts: &'a mut super::FontAllowance,
        images: &'a mut super::ImageAllowance,
    },
}

#[derive(Debug)]
pub(crate) struct CallerStylesheets {
    pub(crate) author: Vec<super::StylesheetRef>,
    pub(crate) user: Option<super::StylesheetRef>,
}

#[derive(Debug)]
pub(crate) struct JobDecisions {
    pub(crate) medium: super::MediaEnvironment,
    pub(crate) facts: super::DocumentFacts,
    pub(crate) warnings: Vec<super::Warning>,
}

pub(crate) trait DocumentJob {
    #[must_use = "a document job must return its complete output or fatal cause"]
    fn render(
        self,
        inputs: &[super::InputRef],
        sheets: CallerStylesheets,
    ) -> Result<super::RenderOutcome, super::Error>;
}

#[derive(Debug)]
pub(crate) struct PreparedDocument<'a> {
    pub(crate) input: &'a super::InputRef,
    pub(crate) occurrence: std::num::NonZeroUsize,
    pub(crate) pages: super::Pages,
    pub(crate) intent: super::RenderingIntent,
    pub(crate) furniture: super::PageFurniture,
    pub(crate) assets: super::Assets,
    pub(crate) warnings: Vec<super::Warning>,
    pub(crate) link_refusals: super::LinkRefusals,
    pub(crate) fragment_sources: crate::fragments::FragmentSources,
}

#[derive(Debug, Default)]
pub(crate) struct LoadedBands<'a> {
    pub(crate) top: Option<std::borrow::Cow<'a, str>>,
    pub(crate) bottom: Option<std::borrow::Cow<'a, str>>,
}

#[derive(Debug)]
pub(crate) struct BandWork<'a> {
    pub(crate) nodes: &'a mut super::Allowance<super::DomNodes>,
    pub(crate) linked: &'a mut super::LinkedAllowance,
    pub(crate) warnings: &'a mut Vec<super::Warning>,
    pub(crate) link_refusals: &'a mut super::LinkRefusals,
}

pub(crate) trait BandPreparation {
    #[must_use = "compiled band documents must be stamped or explicitly refused"]
    fn compile(
        &self,
        sources: &LoadedBands<'_>,
        furnitures: &mut super::PageFurnitures,
        fonts: &crate::font::FontTable,
        work: &mut BandWork<'_>,
    ) -> super::Subdocuments;
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct OutputPolicy {
    pub(crate) colours: super::OutputColours,
    pub(crate) external_links: super::ExternalLinks,
}

impl OutputPolicy {
    #[must_use]
    pub(crate) fn from_options(options: &super::RenderOptions) -> Self {
        Self {
            colours: options.output_colours,
            external_links: options.external_links,
        }
    }
}
