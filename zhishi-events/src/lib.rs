//! 知时日历「记事」插件（数据 / 规则 / 调度 + C ABI）。
//!
//! 宿主在功能设置中启用后才 `LoadLibraryW` 加载 `plugins\zhishi-events.dll`：
//! - `ffi`：C ABI（`ze_create / ze_call / ze_destroy`），JSON in/out；
//! - `model` / `repeat` / `lunar` / `day`：数据模型、农历与周期规则；
//! - `query`：徽标 / 悬停气泡 / 列表分组查询；
//! - `engine`：提醒调度与整点报时（宿主每秒调用一次 `tick`）。

pub mod day;
pub mod engine;
pub mod ffi;
pub mod lunar;
pub mod model;
pub mod query;
pub mod repeat;
