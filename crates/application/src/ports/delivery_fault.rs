#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DeliveryAttempt {
    pub ordinal: u64,
    pub cursor: u64,
    pub connection_id: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryFault {
    Pass,
    Drop,
    Delay { millis: u64 },
    Reorder,
}

pub trait DeliveryFaultPort: Send + Sync {
    fn fault_for(&self, attempt: &DeliveryAttempt) -> DeliveryFault;
}
