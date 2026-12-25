//! Панель «ГОСТ» и рабочее пространство. Описаны один раз, в `package/plugin.json`:
//! SolidCraft сверяет то, что отвечает плагин, с манифестом.

use crate::Plugin;
use crate::craft::plugin::types::PluginError;
use crate::craft::plugin::ui::{
    ButtonSpec, Declarations, DesignKind, DockZone, Layout, ListSpec, Node, PanelSpec, RibbonGroup,
    RibbonTab, Tab, UiEvent, Widget, WorkspaceSpec,
};
use crate::exports::craft::plugin::ui_provider::Guest;
use serde_json::Value;

const MANIFEST: &str = include_str!("../package/plugin.json");

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_string()
}

fn list(value: &Value) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten()
}

fn index(value: &Value) -> u32 {
    value
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .unwrap_or(0)
}

fn zone(value: &Value) -> DockZone {
    match value.as_str() {
        Some("left") => DockZone::Left,
        Some("bottom") => DockZone::Bottom,
        _ => DockZone::Right,
    }
}

fn button(button: &Value) -> ButtonSpec {
    ButtonSpec {
        label: text(&button["label"]),
        icon: None,
        entry: text(&button["entry"]),
    }
}

fn widget(value: &Value) -> Widget {
    if let Some(spec) = value.get("button") {
        Widget::Button(button(spec))
    } else if let Some(tabs) = value.get("tabs") {
        Widget::Tabs(
            list(tabs)
                .map(|tab| Tab {
                    label: text(&tab["label"]),
                    child: index(&tab["child"]),
                })
                .collect(),
        )
    } else if let Some(list_) = value.get("item-list") {
        Widget::ItemList(ListSpec {
            bind: text(&list_["bind"]),
            on_select: list_["on_select"].as_str().map(str::to_string),
        })
    } else if let Some(group) = value.get("group") {
        Widget::Group(list(group).map(index).collect())
    } else {
        Widget::Text(text(&value["text"]))
    }
}

fn panel(value: &Value) -> PanelSpec {
    PanelSpec {
        id: text(&value["id"]),
        title: text(&value["title"]),
        zones: list(&value["zones"]).map(zone).collect(),
        layout: Layout {
            root: index(&value["layout"]["root"]),
            nodes: list(&value["layout"]["nodes"])
                .map(|node| Node {
                    widget: widget(&node["widget"]),
                })
                .collect(),
        },
    }
}

fn workspace(value: &Value) -> WorkspaceSpec {
    WorkspaceSpec {
        id: text(&value["id"]),
        name: text(&value["name"]),
        icon: text(&value["icon"]),
        applies_to: list(&value["applies_to"])
            .map(|kind| match kind.as_str() {
                Some("assembly") => DesignKind::Assembly,
                Some("sketch") => DesignKind::Sketch,
                Some("drawing") => DesignKind::Drawing,
                _ => DesignKind::Part,
            })
            .collect(),
        ribbon: list(&value["ribbon"])
            .map(|tab| RibbonTab {
                name: text(&tab["name"]),
                groups: list(&tab["groups"])
                    .map(|group| RibbonGroup {
                        name: text(&group["name"]),
                        entries: list(&group["entries"]).map(text).collect(),
                    })
                    .collect(),
            })
            .collect(),
        panels: list(&value["panels"])
            .map(|place| (zone(&place[0]), list(&place[1]).map(text).collect()))
            .collect(),
        builtin_panels: list(&value["builtin_panels"]).map(text).collect(),
        on_enter: None,
        on_exit: None,
    }
}

impl Guest for Plugin {
    fn describe() -> Declarations {
        let manifest: Value = serde_json::from_str(MANIFEST).unwrap_or_default();
        let ui = &manifest["runtime"]["ui"];
        Declarations {
            ui_version: index(&ui["ui_version"]),
            panels: list(&ui["panels"]).map(panel).collect(),
            workspaces: list(&ui["workspaces"]).map(workspace).collect(),
        }
    }

    // Нажатие кнопки и так запускает команду, здесь делать нечего.
    fn on_event(event: UiEvent) -> Result<(), PluginError> {
        crate::host::note(&format!(
            "event {} {} {:?}",
            event.panel, event.path, event.row
        ));
        if event.panel == "tt" {
            crate::commands::pick(&event.path, event.row.as_deref())?;
        }
        Ok(())
    }

    fn on_enter(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }

    fn on_exit(_workspace: String) -> Result<(), PluginError> {
        Ok(())
    }
}
