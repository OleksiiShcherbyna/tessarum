//! New sizes for panes. A new width makes a terminal wrap its whole history again, on the thread
//! that draws the window: tenths of a second for a long one, and seconds for a tab of them while
//! a divider or the window is being dragged. So the panes that are quick to do it follow at
//! once, the slow ones wait until the dragging stops, and those due together work side by side.

use super::*;
use std::time::Instant;

/// How often the sizes that were asked for are looked at.
pub(super) const SIZE_TICK: Duration = Duration::from_millis(16);
/// A pane that last took longer than this to wrap its history waits for the dragging to stop.
const SLOW: Duration = Duration::from_millis(8);
/// The dragging has stopped when no new size was asked for this long.
const SETTLED: Duration = Duration::from_millis(150);

impl App {
    /// Notes the size a pane should have. [`App::apply_sizes`] gives it.
    pub(super) fn want_size(&mut self, pane: PaneId, cols: u16, rows: u16) {
        if let Some(p) = self.panes.get_mut(&pane) {
            p.wanted = Some((cols, rows));
            self.size_asked = Instant::now();
        }
    }

    /// Whether some pane waits for a size.
    pub(super) fn sizes_waiting(&self) -> bool {
        self.panes.values().any(|p| p.wanted.is_some())
    }

    /// Gives the sizes that are due at `now`.
    pub(super) fn apply_sizes(&mut self, now: Instant) {
        let settled = now.saturating_duration_since(self.size_asked) >= SETTLED;
        let cell = (
            self.metrics.width.round() as u32,
            self.metrics.height.round() as u32,
        );
        let due: Vec<_> = self
            .panes
            .iter_mut()
            .filter(|(_, p)| settled || p.reflow < SLOW)
            .filter_map(|(id, p)| Some((*id, Arc::clone(&p.session), p.wanted.take()?)))
            .collect();
        if due.is_empty() {
            return;
        }
        let took: Vec<(PaneId, Duration)> = std::thread::scope(|scope| {
            let work: Vec<_> = due
                .into_iter()
                .map(|(id, session, (cols, rows))| {
                    scope.spawn(move || {
                        let start = Instant::now();
                        // Pictures take their natural size from the size of a cell.
                        session.set_cell_size(cell.0, cell.1);
                        if let Err(e) = session.resize(cols, rows) {
                            tracing::warn!(%e, "resize failed");
                        }
                        (id, start.elapsed())
                    })
                })
                .collect();
            work.into_iter().filter_map(|w| w.join().ok()).collect()
        });
        for (id, time) in took {
            if let Some(p) = self.panes.get_mut(&id) {
                p.reflow = time;
            }
            self.refresh(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_pane_slow_to_wrap_its_history_waits_until_the_dragging_stops() {
        let (mut app, _) = App::boot();
        app.paths = None;
        let pane = app.workspace.active_pane().expect("a pane");
        crate::app::tests::show(&mut app, pane, (80, 24), "hello\n");
        let cols = |app: &App| app.panes[&pane].session.snapshot().expect("snapshot").cols;

        // A quick one follows at the first look.
        app.want_size(pane, 70, 24);
        app.apply_sizes(app.size_asked);
        assert_eq!(cols(&app), 70);

        app.panes.get_mut(&pane).expect("pane").reflow = SLOW * 2;
        for width in [60, 50, 40] {
            app.want_size(pane, width, 24);
            app.apply_sizes(app.size_asked + SETTLED / 2);
            assert_eq!(cols(&app), 70, "still being dragged");
        }
        app.apply_sizes(app.size_asked + SETTLED);
        assert_eq!(cols(&app), 40, "only the last size is given");
        assert!(!app.sizes_waiting());
    }
}
