//! Панель «ГОСТ»: то же, что `runtime.ui` в `package/plugin.json`, SolidCraft сверяет одно с другим.
//!
//! Описание написано кодом, а не читается из манифеста: SolidCraft зовёт `describe` перед каждой
//! командой и на те же инструкции, а заполнению панели при смене документа их дают всего миллион.
//! Разбор манифеста съедал два миллиона.

use crate::Plugin;
use crate::craft::plugin::types::PluginError;
use crate::craft::plugin::ui::{
    Declarations, DockZone, Layout, ListSpec, Node, PanelSpec, Tab, UiEvent, Widget,
};
use crate::exports::craft::plugin::ui_provider::Guest;

fn list(bind: &str, on_select: Option<&str>) -> Node {
    Node {
        widget: Widget::ItemList(ListSpec {
            bind: bind.into(),
            on_select: on_select.map(Into::into),
        }),
    }
}

fn tab(label: &str, child: u32) -> Tab {
    Tab {
        label: label.into(),
        child,
    }
}

impl Guest for Plugin {
    fn describe() -> Declarations {
        let tabs = Node {
            widget: Widget::Tabs(vec![tab("Действия", 1), tab("Справка", 2)]),
        };
        Declarations {
            ui_version: 1,
            panels: vec![PanelSpec {
                id: "gost".into(),
                title: "ГОСТ".into(),
                zones: vec![DockZone::Right, DockZone::Left],
                layout: Layout {
                    root: 0,
                    nodes: vec![tabs, list("/do", Some("pick")), list("/help", None)],
                },
            }],
            workspaces: Vec::new(),
        }
    }

    // Щелчок по строке и так запускает команду, здесь делать нечего.
    fn on_event(_event: UiEvent) -> Result<(), PluginError> {
        Ok(())
    }

    fn on_enter(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }

    fn on_exit(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }
}
