//! A row of the launcher's grid fits its list at any token. The only test of
//! this program, as it writes the global token store.

use gpui::{Context, Pixels, TestAppContext, Window, div, prelude::*, px};
use ui::Theme;
use ui::patterns::{
    GRID_COLUMNS, LauncherFrame, Lead, ScopeChip, ThumbCell, cell_gap, wide_columns,
};

struct Grid(usize);

impl Render for Grid {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let cells = (0..self.0).map(|ix| {
            let picture = Lead::Swatch(gpui::red());
            div()
                .debug_selector(move || format!("cell-{ix}"))
                .child(ThumbCell::new(ix, picture, "Name").selected(true))
        });
        let row = div().flex().gap(cell_gap()).children(cells);
        let list = div().size_full().debug_selector(|| "list".into());
        LauncherFrame::new(ScopeChip::none(), div())
            .index(list.child(row))
            .columns(self.0)
    }
}

#[gpui::test]
fn a_row_of_cells_fits_the_list(cx: &mut TestAppContext) {
    cx.update(|cx| Theme::set(Theme::default(), cx));
    let (grid, cx) = cx.add_window_view(|_, _| Grid(GRID_COLUMNS));
    let mut drawn = |window: f32, index: Option<f32>, border: Option<f32>| {
        cx.update(|_, cx| {
            let mut theme = Theme::default();
            theme.set_token(|t| &mut t.size.launcher_index_width, index);
            theme.set_token(|t| &mut t.border.width, border);
            Theme::set(theme, cx);
        });
        let wide = wide_columns(px(window));
        let [narrow, wide_cell] = [GRID_COLUMNS, wide].map(|columns| -> Pixels {
            grid.update(cx, |grid, cx| {
                grid.0 = columns;
                cx.notify();
            });
            cx.run_until_parked();
            let list = cx.debug_bounds("list").unwrap();
            let first = cx.debug_bounds("cell-0").unwrap();
            let last: &'static str = format!("cell-{}", columns - 1).leak();
            let last = cx.debug_bounds(last).unwrap();
            assert_eq!(first.left(), list.left());
            assert!(last.right() <= list.right(), "{last:?} in {list:?}");
            assert_eq!(first.size.width, last.size.width);
            first.size.width
        });
        assert_eq!(narrow, wide_cell);
        (narrow, wide)
    };
    assert_eq!(drawn(1100., None, None), (px(147.), 4));
    assert_eq!(drawn(1100., Some(40.), None), (px(67.), 8));
    assert_eq!(drawn(1100., None, Some(4.)), (px(144.), 4));
    // Never wider than its token.
    assert_eq!(drawn(1100., Some(120.), None), (px(148.), 3));
    // A narrow window has no room for more.
    assert_eq!(drawn(720., None, None), (px(147.), 2));
}
