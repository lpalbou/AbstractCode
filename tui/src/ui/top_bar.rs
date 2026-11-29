//! Labelled terminal equivalents of the WUI Docs/Appearance/About/account controls.
use crate::{
    runner::Cmd,
    store::AccountIdentity,
    store::{Conn, Store},
    ui::{chrome, UiCtx},
};
use abstracttui::{
    app::anchored::{DismissReason, Popup},
    app::{ContextMenu, ContextMenuItem},
    prelude::*,
    text,
};
use std::{
    cell::{Cell, RefCell},
    rc::Rc,
};

pub struct Action {
    pub id: &'static str,
    pub label: String,
    pub rect: Rect,
}

/// One layout authority for drawing and popup placement. Hit testing belongs to ActionId.
pub fn right_plan(rect: Rect, account: &AccountIdentity, conn: &Conn) -> Vec<Action> {
    let orb = match conn {
        Conn::Ok => "●",
        Conn::Unknown => "◌",
        Conn::Down(..) => "✗",
    };
    let user = account.name().unwrap_or("Account");
    let account = format!("◎ {} {orb} ▾", text::truncate_ellipsis(user, 16));
    let items = if rect.w >= 140 {
        vec![
            (chrome::ACT_DOCS, "▤ Docs".into()),
            (chrome::ACT_THEME, "◐ Theme".into()),
            (chrome::ACT_ABOUT, "i About".into()),
            (chrome::ACT_ACCOUNT, account),
        ]
    } else {
        vec![
            (chrome::ACT_MENU, "Menu ▾".into()),
            (chrome::ACT_ACCOUNT, account),
        ]
    };
    let total: i32 = items
        .iter()
        .map(|(_, s): &(&str, String)| text::width(s))
        .sum::<i32>()
        + (items.len() as i32 - 1) * 3;
    let mut x = (rect.right() - 1 - total).max(rect.x);
    items
        .into_iter()
        .map(|(id, label)| {
            let width = text::width(&label);
            let action = Action {
                id,
                label,
                rect: Rect::new(x, rect.y, width, 1),
            };
            x += width + 3;
            action
        })
        .collect()
}

pub fn open_tools(cx: Scope, store: Store, ctx: &UiCtx, anchor: Rect) {
    let context = ctx.clone();
    ContextMenu::new([
        ContextMenuItem::new("tools", "Tools").hint("choices for this session"),
        ContextMenuItem::new("skills", "Skills").hint(format!(
            "{} attached",
            store.selected_skills.with_untracked(|s| s.len())
        )),
        ContextMenuItem::new("mcp", "MCP servers").hint(format!(
            "{} declared by Gateway",
            store.mcp_servers.with_untracked(|s| s.len())
        )),
    ])
    .overlays(&ctx.overlays)
    .min_width(34)
    .on_action(move |key| match key {
        "tools" => {
            context.send(Cmd::LoadTools);
            super::modals::open_tools(cx, store, &context);
        }
        "skills" => {
            context.send(Cmd::LoadSkills);
            super::modals::open_skills(cx, store, &context);
        }
        "mcp" => {
            context.send(Cmd::LoadMcp);
            super::modals::open_mcp(cx, store, &context);
        }
        _ => {}
    })
    .open(cx, Point::new(anchor.x, anchor.bottom()));
}

/// The account menu's rows for one identity (the bar's [`right_plan`]
/// reads the same [`AccountIdentity::name`]).
fn account_items(account: &AccountIdentity, gateway_label: &str) -> Vec<ContextMenuItem> {
    let mut items = vec![
        ContextMenuItem::new("identity", account.menu_line()).disabled(true),
        ContextMenuItem::new("host", format!("Gateway: {gateway_label}")).disabled(true),
        ContextMenuItem::new("status", "Connection status"),
        ContextMenuItem::new("companion-chat", "Companion"),
        ContextMenuItem::new("companion", "Companion settings"),
        ContextMenuItem::new("copy-user", "Copy user id")
            .disabled(account.copyable_user_id().is_none()),
        ContextMenuItem::new("disconnect", "Disconnect this terminal…"),
    ];
    if !account.tenant_id.is_empty() && account.tenant_id != "default" {
        items.insert(
            1,
            ContextMenuItem::new("tenant", format!("Tenant: {}", account.tenant_id)).disabled(true),
        );
    }
    if !account.error.is_empty() {
        items.insert(
            1,
            ContextMenuItem::new("identity-error", account.error.clone()).disabled(true),
        );
    }
    items
}

/// The open account menu is still the top-most overlay: no dialog is open
/// and nothing opened above it (a toast aside: it takes no input).
fn account_menu_on_top(ctx: &UiCtx, z: i32) -> bool {
    use abstracttui::app::TOAST_Z;
    let top = ctx.overlays.top_z();
    !ctx.modal_open() && (top == z || (top == TOAST_Z && z < TOAST_Z))
}

/// Open the account menu. A menu's rows are fixed when it opens, so while
/// it is open a change of the identity (the `/me` answer arriving) reopens
/// it in place with the new rows, only while it is the top-most overlay;
/// otherwise it is rebuilt the next time it opens.
pub fn open_account(cx: Scope, store: Store, ctx: &UiCtx, anchor: Rect) {
    ctx.send(Cmd::LoadAccount);
    let watch = cx.child();
    // The open menu and its overlay z (it opens above everything live).
    let popup: Rc<RefCell<Option<(Popup, i32)>>> = Rc::default();
    let shown: Rc<RefCell<Vec<ContextMenuItem>>> = Rc::default();
    let replacing = Rc::new(Cell::new(false));
    let closed = Rc::new(Cell::new(false));
    let context = ctx.clone();
    watch.effect(move || {
        if closed.get() {
            return;
        }
        let account = store.account.get();
        let items = account_items(&account, &context.gateway_label);
        if *shown.borrow() == items {
            return;
        }
        let on_top = popup
            .borrow()
            .as_ref()
            .is_none_or(|(_, z)| account_menu_on_top(&context, *z));
        if !on_top {
            return;
        }
        let previous = popup.borrow_mut().take().map(|(p, _)| p);
        if let Some(previous) = previous {
            replacing.set(true);
            previous.dismiss(DismissReason::Commit);
            replacing.set(false);
        }
        *shown.borrow_mut() = items.clone();
        let action_ctx = context.clone();
        let (replacing, closed_by_user) = (replacing.clone(), closed.clone());
        let opened = abstracttui::reactive::untrack(|| {
            ContextMenu::new(items)
                .overlays(&context.overlays)
                .min_width(32)
                .on_dismiss(move |_| {
                    if !replacing.get() {
                        closed_by_user.set(true);
                        if watch.is_alive() {
                            watch.dispose();
                        }
                    }
                })
                .on_action(move |key| match key {
                    "companion-chat" => super::companion_view::open_conversation(store),
                    "companion" => super::companion_view::settings(cx, store, &action_ctx),
                    "status" => {
                        super::chrome_action(cx, store, &action_ctx, chrome::ACT_CONNECTION);
                    }
                    "copy-user" => {
                        if let Some(id) = account.copyable_user_id() {
                            abstracttui::app::selection::copy_to_clipboard(id.to_string());
                            store.notify("Copied user id");
                        }
                    }
                    "disconnect" => confirm_disconnect(cx, store, &action_ctx),
                    _ => {}
                })
                .open(cx, Point::new(anchor.x, anchor.bottom()))
        });
        if opened.is_none() {
            closed.set(true);
        }
        *popup.borrow_mut() = opened.map(|p| (p, context.overlays.top_z()));
    });
}

pub fn open_menu(
    cx: Scope,
    store: Store,
    ctx: &UiCtx,
    anchor: Rect,
    theme: super::theme_menu::TriggerState,
) {
    let context = ctx.clone();
    ContextMenu::new([
        ContextMenuItem::new(chrome::ACT_WORKFLOW, "Workflow"),
        ContextMenuItem::new(chrome::ACT_MODEL, "Model"),
        ContextMenuItem::new(chrome::ACT_DOCS, "Docs assistant"),
        ContextMenuItem::new("companion-chat", "Companion"),
        ContextMenuItem::new(chrome::ACT_THEME, "Theme"),
        ContextMenuItem::new(chrome::ACT_ABOUT, "About AbstractCode"),
        ContextMenuItem::new(chrome::ACT_CONNECTION, "Connection status"),
    ])
    .overlays(&ctx.overlays)
    .on_action(move |id| {
        if id == "companion-chat" {
            super::companion_view::open_conversation(store);
        } else if id == chrome::ACT_THEME {
            super::theme_menu::open(cx, &context, theme, anchor);
        } else {
            super::chrome_action(cx, store, &context, id);
        }
    })
    .open(cx, Point::new(anchor.x, anchor.bottom()));
}

fn confirm_disconnect(cx: Scope, store: Store, ctx: &UiCtx) {
    let context = ctx.clone();
    let escape = ctx.clone();
    ctx.open_blocking_modal(cx, Size::new(64, 12), move |mcx| {
        let stay = context.clone();
        Element::new().style(LayoutStyle::column().gap(1)).shortcut(KeyChord::plain(Key::Escape),move |_| escape.close_modal())
            .child(MarkdownView::new("**Disconnect this terminal?**\n\nClear the saved sign-in (and end its session on the Gateway) and close this client. Runs already on the Gateway continue. On the Gateway's own computer, the next launch signs in through this computer's gateway; a token supplied through your shell can still apply.").view(mcx))
            .child(Button::new("Stay connected").on_click(move || stay.close_modal()).view(mcx))
            .child(Button::new("Disconnect and exit").on_click(move || {
                if context.client.uses_session() {
                    // Best effort: a session the gateway cannot end now ends
                    // on its own when its time is up.
                    let _ = context.client.session_logout();
                }
                match crate::config::write_login(None,None) {
                    Ok(_) => {context.send(Cmd::StopFollows);context.quitter.quit();},
                    Err(e) => store.notify(format!("Could not clear saved sign-in: {e}")),
                }
            }).view(mcx)).build()
    });
}
