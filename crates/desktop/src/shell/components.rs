use super::route::Route;
use crate::metrics;
use gpui_kit::component::{
    ActiveTheme, Collapsible, Icon, Selectable, StyledExt,
    button::{Button, ButtonVariants},
    sidebar::SidebarItem,
    table::{Table, TableBody, TableCell, TableHead, TableHeader, TableRow},
};
use gpui_kit::{
    App, ClickEvent, ElementId, IntoElement, ParentElement, RenderOnce, SharedString, Styled,
    Window, div, prelude::FluentBuilder, rems,
};
use std::rc::Rc;

type SelectRoute = Rc<dyn Fn(Route, &ClickEvent, &mut Window, &mut App)>;
#[derive(Clone)]
pub(super) struct Navigation {
    active: Route,
    collapsed: bool,
    select: SelectRoute,
}
impl Navigation {
    pub fn new(active: Route, select: SelectRoute) -> Self {
        Self {
            active,
            collapsed: false,
            select,
        }
    }
    pub fn item(&self, route: Route) -> Button {
        let selected = self.active == route;
        let select = self.select.clone();
        Button::new(route.id())
            .ghost()
            .selected(selected)
            .accessibility_label(route.title())
            .w_full()
            .h(rems(metrics::NAVIGATION_HEIGHT))
            .when(!self.collapsed, |button| {
                // Button's internal label region is centered in Kit 0.12.0.
                // A full-width content row owns left alignment; the Button keeps
                // keyboard, focus, selection and accessibility behavior.
                button.child(
                    div()
                        .flex()
                        .w_full()
                        .min_w_0()
                        .items_center()
                        .justify_start()
                        .gap_2()
                        .child(Icon::new(route.icon()).size_4())
                        .child(
                            div()
                                .flex_1()
                                .min_w_0()
                                .text_left()
                                .text_ellipsis()
                                .child(route.title()),
                        ),
                )
            })
            .when(self.collapsed, |button| {
                button.icon(Icon::new(route.icon())).tooltip(route.title())
            })
            .on_click(move |event, window, cx| select(route, event, window, cx))
    }
}
impl Collapsible for Navigation {
    fn is_collapsed(&self) -> bool {
        self.collapsed
    }
    fn collapsed(mut self, value: bool) -> Self {
        self.collapsed = value;
        self
    }
}
impl SidebarItem for Navigation {
    fn render(self, _: impl Into<ElementId>, _: &mut Window, _: &mut App) -> impl IntoElement {
        div().flex().flex_col().gap_2().children(
            Route::ALL
                .into_iter()
                .filter(|route| *route != Route::Settings)
                .map(|route| self.item(route)),
        )
    }
}

#[derive(IntoElement)]
pub(super) struct EmptyState {
    title: SharedString,
    description: SharedString,
}
impl EmptyState {
    pub fn new(title: impl Into<SharedString>, description: impl Into<SharedString>) -> Self {
        Self {
            title: title.into(),
            description: description.into(),
        }
    }
}
impl RenderOnce for EmptyState {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        div()
            .w_full()
            .min_w_0()
            .text_center()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_3()
            .py_12()
            .px_6()
            .child(div().font_semibold().child(self.title))
            .child(
                div()
                    .text_color(cx.theme().muted_foreground)
                    .child(self.description),
            )
    }
}

/// A bounded empty table; populated collections will use DataTable in their feature.
pub(super) fn empty_table(
    title: &'static str,
    headers: &[&'static str],
    empty: EmptyState,
) -> Table {
    Table::new()
        .accessibility_label(title)
        .child(TableHeader::new().child(
            TableRow::new().children(headers.iter().map(|header| TableHead::new().child(*header))),
        ))
        .child(
            TableBody::new().child(
                TableRow::new().child(
                    TableCell::new()
                        .col_span(headers.len())
                        .text_center()
                        .child(empty),
                ),
            ),
        )
}
