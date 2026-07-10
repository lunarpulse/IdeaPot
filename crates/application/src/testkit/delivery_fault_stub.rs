use crate::ports::delivery_fault::{DeliveryAttempt, DeliveryFault, DeliveryFaultPort};

#[derive(Debug, Clone)]
pub struct ScriptedDeliveryFaultPort {
    script: Vec<DeliveryFault>,
}

impl ScriptedDeliveryFaultPort {
    pub fn new(script: Vec<DeliveryFault>) -> Self {
        Self { script }
    }
}

impl DeliveryFaultPort for ScriptedDeliveryFaultPort {
    fn fault_for(&self, attempt: &DeliveryAttempt) -> DeliveryFault {
        let Ok(script_len) = u64::try_from(self.script.len()) else {
            return DeliveryFault::Pass;
        };
        if script_len == 0 {
            return DeliveryFault::Pass;
        }
        let index = attempt.ordinal % script_len;
        usize::try_from(index)
            .ok()
            .and_then(|index| self.script.get(index))
            .copied()
            .unwrap_or(DeliveryFault::Pass)
    }
}
