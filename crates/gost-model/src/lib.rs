//! Общий формат данных. На него опираются все задачи, поэтому меняется он только
//! отдельной задачей (см. AGENTS.md, «Общий формат»).
//!
//! Правило проекта: чего нет в исходных данных, то остаётся пустым (`None`) и попадает
//! в замечания. Значения не угадываются.

mod assembly;
mod reference;
mod tables;

pub use assembly::{Assembly, FORMAT_VERSION, Item, Properties, Quantity, Section, Usage};
pub use reference::{Finding, Severity, Source, StandardRef};
pub use tables::{Fastener, Fasteners, Material, Materials};
