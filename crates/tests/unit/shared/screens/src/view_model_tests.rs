//! The history window the transcript reads beside the session.

use systemprompt_models::session::transcript::HistoryWindow;
use systemprompt_screens::states::{ScreenState, ScreenStates};

#[test]
fn earlier_history_makes_the_transcript_partial() {
    let window = |shown, earlier, loading_earlier| HistoryWindow {
        shown,
        earlier,
        loading_earlier,
    };
    assert_eq!(window(0, 0, true).screen_state(), ScreenState::Loading);
    assert_eq!(window(0, 0, false).screen_state(), ScreenState::Empty);
    assert_eq!(window(20, 31, false).screen_state(), ScreenState::Partial);
    assert_eq!(window(20, 0, false).screen_state(), ScreenState::Ready);
}
