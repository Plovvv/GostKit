//! Правила ГОСТ. Не знает ни про какую САПР: на входе и выходе типы `gost-model`.
//!
//! Модули объявлены заранее, чтобы параллельные задачи не правили этот файл.

pub mod checks;
pub mod documents;
pub mod export;
pub mod hole_label;
pub mod local_section;
pub mod mass;
pub mod phrases;
pub mod positions;
pub mod profiles;
pub mod requirements;
pub mod roughness;
pub mod sheet;
pub mod spec;
pub mod title_block;
