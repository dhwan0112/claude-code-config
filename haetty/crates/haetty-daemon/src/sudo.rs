use haetty_proto::wire::{DaemonMsg, Secret, SessionId, SudoOutcome, SudoStep};

use crate::{ClientId, Daemon};

impl Daemon {
    pub(crate) fn sudo_request(
        &mut self,
        c: ClientId,
        req: u32,
        _: Option<SessionId>,
        _: Secret<Option<String>>,
        _: Secret<Vec<String>>,
        _: Secret<Option<String>>,
    ) {
        self.reply(c, DaemonMsg::SudoResult { req, outcome: SudoOutcome::refused("no window shows a request yet") });
    }

    pub(crate) fn sudo_answer(&mut self, _: ClientId, _: u64, _: SudoStep) {}
}
