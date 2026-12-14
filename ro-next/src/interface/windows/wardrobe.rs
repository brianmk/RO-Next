//! Wardrobe window, ported from the RO Classic Plus client.
//!
//! The source wardrobe is a sprite browser: a searchable catalogue of headgear
//! on the left, an inspector for the selected sprite on the right. This port
//! keeps that shape but sources the catalogue from the client archives
//! (`accname.lub` / `accessoryid.lub` / the `jobs.ron` headgear path template)
//! instead of the server's hand-written `wardrobe.json`.
//!
//! Sprite thumbnails, obtainability, loyalty stock and the costume batch are
//! server/asset-heavy additions and are deliberately left for the next slice;
//! the window states what it can and cannot show instead of inventing values.

use std::sync::Arc;

use ro_next_interface::components::text_box::DefaultHandler;
use ro_next_interface::element::store::{ElementStore, ElementStoreMut};
use ro_next_interface::element::{Element, ElementBox};
use ro_next_interface::layout::{Resolvers, WindowLayout, with_single_resolver};
use ro_next_interface::prelude::ComputedSelector;
use ro_next_interface::window::{CustomWindow, Window};
use rust_state::{PathExt, Selector, State};

use crate::input::InputEvent;
use crate::interface::windows::WindowClass;
use crate::loaders::OverflowBehavior;
use crate::state::theme::InterfaceThemeType;
use crate::state::wardrobe::WardrobePathExt;
use crate::state::{ClientState, ClientStatePathExt, client_state};
use crate::world::wardrobe::{self, WardrobeEntry};

pub struct WardrobeWindow {
    entries: Arc<Vec<WardrobeEntry>>,
}

impl WardrobeWindow {
    pub fn new(entries: Vec<WardrobeEntry>) -> Self {
        Self {
            entries: Arc::new(entries),
        }
    }

    fn header_text(&self) -> String {
        let with_sprite = self.entries.iter().filter(|entry| entry.has_sprite()).count();

        format!(
            "{} headgear view ids from the client data ({with_sprite} with a male or female sprite). Search by name, resource or view id. \
             Thumbnails and obtainability will follow in the next slice.",
            self.entries.len()
        )
    }

    fn inspector_text(entries: Arc<Vec<WardrobeEntry>>) -> impl Selector<ClientState, String> {
        ComputedSelector::new_default(move |state: &ClientState| {
            let wardrobe_state = client_state().wardrobe().follow_safe(state);

            let Some(view_id) = wardrobe_state.selected else {
                return "Pick a headgear from the catalogue.".to_owned();
            };

            match entries.iter().find(|entry| entry.view_id == view_id) {
                Some(entry) => entry.detail_text(),
                None => format!("View id {view_id} is not part of the client catalogue."),
            }
        })
    }
}

impl CustomWindow<ClientState> for WardrobeWindow {
    fn window_class() -> Option<WindowClass> {
        Some(WindowClass::Wardrobe)
    }

    fn to_window<'a>(self) -> impl Window<ClientState> + 'a {
        use ro_next_interface::prelude::*;

        let query_path = client_state().wardrobe().query();
        let header = self.header_text();
        let inspector = Self::inspector_text(self.entries.clone());
        let entries = self.entries.clone();

        struct WardrobeSearch;

        window! {
            title: "Wardrobe",
            class: Self::window_class(),
            theme: InterfaceThemeType::InGame,
            closable: true,
            resizable: true,
            minimum_width: 640.0,
            maximum_width: 900.0,
            maximum_height: 720.0,
            elements: scroll_view! {
                scroll_bar: true,
                fit_content_height: true,
                children: (
                    text! {
                        text: header,
                        overflow_behavior: OverflowBehavior::LineBreak,
                    },
                    text_box! {
                        ghost_text: "Search headgear by name, resource or view id",
                        state: query_path,
                        input_handler: DefaultHandler::<_, _, 40>::new(query_path, |_: &State<ClientState>, _: &mut EventQueue<ClientState>| {}),
                        focus_id: WardrobeSearch,
                        overflow_behavior: OverflowBehavior::Shrink,
                    },
                    split! {
                        gaps: theme().window().gaps(),
                        children: (
                            WardrobeList::new(entries.clone()),
                            text! {
                                text: inspector,
                                overflow_behavior: OverflowBehavior::LineBreak,
                            },
                        ),
                    },
                ),
            },
        }
    }
}

/// One button per matching headgear, rebuilt when the search text changes.
struct WardrobeList {
    entries: Arc<Vec<WardrobeEntry>>,
    shown_query: String,
    elements: Vec<ElementBox<ClientState>>,
}

impl WardrobeList {
    fn new(entries: Arc<Vec<WardrobeEntry>>) -> Self {
        Self {
            entries,
            shown_query: String::new(),
            elements: Vec::new(),
        }
    }

    fn rebuild(&mut self, query: &str) {
        self.shown_query = query.to_owned();
        self.elements.clear();

        for entry in wardrobe::filter(&self.entries, query) {
            self.elements.push(self.entry_button(entry));
        }
    }

    fn entry_button(&self, entry: &WardrobeEntry) -> ElementBox<ClientState> {
        use ro_next_interface::prelude::*;

        let marker = match (entry.male_sprite.is_some(), entry.female_sprite.is_some()) {
            (true, true) => "M/F",
            (true, false) => "M",
            (false, true) => "F",
            (false, false) => "no sprite",
        };

        let label = format!("{:>4}   {}   [{marker}]", entry.view_id, entry.label);
        let view_id = entry.view_id;

        ErasedElement::new(button! {
            text: label,
            event: move |_: &State<ClientState>, queue: &mut EventQueue<ClientState>| {
                queue.queue(InputEvent::SelectWardrobeView { view_id });
            },
        })
    }
}

impl Element<ClientState> for WardrobeList {
    type LayoutInfo = ();

    fn create_layout_info(
        &mut self,
        state: &State<ClientState>,
        mut store: ElementStoreMut,
        resolvers: &mut dyn Resolvers<ClientState>,
    ) -> Self::LayoutInfo {
        with_single_resolver(resolvers, |resolver| {
            let path = client_state().wardrobe();
            let query = state.get(&path).query.clone();

            if query != self.shown_query {
                self.rebuild(&query);
            }

            for (index, element) in self.elements.iter_mut().enumerate() {
                element.create_layout_info(state, store.child_store(index as u64), resolver);
            }
        })
    }

    fn lay_out<'a>(
        &'a self,
        state: &'a State<ClientState>,
        store: ElementStore<'a>,
        _: &'a Self::LayoutInfo,
        layout: &mut WindowLayout<'a, ClientState>,
    ) {
        for (index, element) in self.elements.iter().enumerate() {
            element.lay_out(state, store.child_store(index as u64), &(), layout);
        }
    }
}
