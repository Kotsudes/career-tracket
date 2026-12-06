use career_application::{Clock, ClockError};
use career_domain::UtcInstant;
#[derive(Clone, Copy, Debug)]
pub struct SystemClock;
impl Clock for SystemClock {
    fn now(&self) -> Result<UtcInstant, ClockError> {
        Ok(UtcInstant::from_millis(
            chrono::Utc::now().timestamp_millis(),
        )?)
    }
}
