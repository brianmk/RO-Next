//! Fixed-width sidebar next to a content column (e.g. the vertical inventory
//! tab strip of the official 2019 interface).
//!
//! [`Split`](super::split::Split) divides the available width equally between
//! its children; this component keeps the side column at a fixed width and
//! gives the remaining width to the content, both stacked vertically on their
//! own.

use rust_state::State;

use crate::application::Application;
use crate::element::Element;
use crate::element::store::{ElementStore, ElementStoreMut};
use crate::layout::area::PartialArea;
use crate::layout::{Resolver, Resolvers, WindowLayout, with_single_resolver};

pub struct Sidebar<Side, Content> {
    width: f32,
    side: Side,
    content: Content,
}

impl<Side, Content> Sidebar<Side, Content> {
    pub fn new(width: f32, side: Side, content: Content) -> Self {
        Self { width, side, content }
    }
}

impl<App, Side, Content> Element<App> for Sidebar<Side, Content>
where
    App: Application,
    Side: Element<App>,
    Content: Element<App>,
{
    type LayoutInfo = (Side::LayoutInfo, Content::LayoutInfo);

    fn create_layout_info(
        &mut self,
        state: &State<App>,
        mut store: ElementStoreMut,
        resolvers: &mut dyn Resolvers<App>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let available = resolver.push_available_area();
            let text_layouter = resolver.get_text_layouter();
            let side_width = self.width.min(available.width);

            let side_area = PartialArea {
                left: available.left,
                top: available.top,
                width: side_width,
                height: available.height,
            };
            let content_area = PartialArea {
                left: available.left + side_width,
                top: available.top,
                width: (available.width - side_width).max(0.0),
                height: available.height,
            };

            let mut side_resolver = Resolver::new(side_area, 0.0, text_layouter);
            let mut content_resolver = Resolver::new(content_area, 0.0, text_layouter);

            let side = self.side.create_layout_info(state, store.child_store(0), &mut side_resolver);
            let content = self.content.create_layout_info(state, store.child_store(1), &mut content_resolver);

            let used_height = side_resolver.get_used_height().max(content_resolver.get_used_height());
            resolver.commit_used_height(used_height);

            (side, content)
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<App>,
        store: ElementStore<'a>,
        layout_info: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, App>,
    ) {
        self.side.lay_out(state, store.child_store(0), &layout_info.0, layout);
        self.content.lay_out(state, store.child_store(1), &layout_info.1, layout);
    }
}
