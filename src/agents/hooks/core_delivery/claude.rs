use crate::agents::claude::Claude;
use crate::agents::hooks::Provider;

pub const PROVIDER: Provider = Provider {
    agent: &Claude,
    triggers: super::AS_A_SESSION_OR_A_SUBAGENT_STARTS,
    reply: super::the_core,
};
