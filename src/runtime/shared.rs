//! Transactional native-session creation; the registry owns every terminal and PTY.
type Result<T> = std::result::Result<T, &'static str>;
use crate::{
    TabId,
    tabs::{SpawnTab, TabPty, TabRegistry},
};

pub(crate) fn spawn_tab<P: TabPty>(
    tabs: &mut TabRegistry<P>,
    rows: u16,
    columns: u16,
    spawn: impl FnOnce(&SpawnTab) -> Result<P>,
) -> Result<TabId> {
    let request = tabs
        .new_tab(rows, columns)
        .map_err(|_| "tab allocation limit reached")?;
    let result =
        spawn(&request).and_then(|pty| tabs.attach_pty(pty).map_err(|_| "invalid spawned tab"));
    if let Err(error) = result {
        tabs.close(request.tab);
        return Err(error);
    }
    Ok(request.tab)
}

/// A stale close does nothing; only the returned session is dropped/reaped.
#[cfg(any(test, target_os = "linux"))]
pub(crate) fn close_tab<P: TabPty>(tabs: &mut TabRegistry<P>, id: TabId) -> bool {
    tabs.close(id).is_some()
}

/// Bounded exit metadata, never terminal payloads. EOF policy is close-after-drain.
#[derive(Default)]
pub(crate) struct ExitHistory(
    pub std::collections::VecDeque<(TabId, Option<std::process::ExitStatus>)>,
);
impl ExitHistory {
    pub fn record<P: TabPty>(
        &mut self,
        tabs: &mut TabRegistry<P>,
        id: TabId,
        status: Option<std::process::ExitStatus>,
    ) {
        if tabs.get(id).is_none() || self.0.iter().any(|(old, _)| *old == id) {
            return;
        }
        if let Some(status) = status {
            tabs.apply_effect(&crate::AppEffect::PtyExited { tab: id, status });
        }
        if self.0.len() == crate::tabs::MAX_TABS {
            self.0.pop_front();
        }
        self.0.push_back((id, status));
    }
}

pub(crate) fn active_title<P: TabPty>(tabs: &TabRegistry<P>) -> &str {
    tabs.active()
        .and_then(|id| tabs.get(id))
        .map(|tab| tab.title())
        .unwrap_or(crate::APP_NAME)
}

/// A stopped Tab's tiny diagnostic is not a replacement shell's initial size.
pub(crate) fn new_tab_size<P: TabPty>(
    tabs: &TabRegistry<P>,
    rows: u32,
    columns: u32,
) -> Option<crate::pty::PtySize> {
    let tab = tabs.get(tabs.active()?)?;
    let (rows, columns) = if tab.failure().is_some() || tab.font_size.is_some() {
        tabs.initial_size(rows, columns)
    } else {
        let snapshot = tab.terminal().snapshot()?;
        (snapshot.rows as u16, snapshot.columns as u16)
    };
    Some(crate::pty::PtySize { rows, columns })
}
