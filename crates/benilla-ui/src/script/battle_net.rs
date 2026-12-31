//! 3.3.5a's Battle.net verbs, answered for a client with no Battle.net session.
//!
//! Each binding first asks the login client for a live Battle.net connection with its features on;
//! without one it answers zero or false. benilla only logs in to a realm, never to Battle.net, so
//! that is every answer it can give: `FriendsMicroButton`'s `OnLoad` and `FriendsFrame` read the
//! counts unguarded (`FriendsFrame.lua:346`, `:452`).

use mlua::Lua;

/// With no session these answer one 0, ahead of their argument check.
const ZERO: &[&str] = &[
    "BNGetNumConversationMembers", // `0x536220`
    "BNGetNumFriendToons",         // `0x5349f0`
    "BNGetSelectedBlock",          // `0x536790`
    "BNGetSelectedFriend",         // `0x537600`
    "BNGetSelectedToonBlock",      // `0x536d40`
];

/// With no session these return no value and do nothing, ahead of their argument check.
const NOTHING: &[&str] = &[
    "BNAcceptFriendInvite",        // `0x5355c0`
    "BNCreateConversation",        // `0x535ce0`
    "BNDeclineFriendInvite",       // `0x535660`
    "BNGetBlockedInfo",            // `0x53a540`
    "BNGetBlockedToonInfo",        // `0x536970`
    "BNGetConversationInfo",       // `0x536330`
    "BNGetConversationMemberInfo", // `0x53a150`
    "BNGetCustomMessageTable",     // `0x535aa0`
    "BNGetFOFInfo",                // `0x537240`
    "BNGetFriendInfo",             // `0x539bf0`
    "BNGetFriendInfoByID",         // `0x539cc0`
    "BNGetFriendInviteInfo",       // `0x535180`
    "BNGetFriendToonInfo",         // `0x539d70`
    "BNGetInfo",                   // `0x5343f0`
    "BNGetNumFOF",                 // `0x5370d0`
    "BNGetToonInfo",               // `0x539f90`
    "BNInviteToConversation",      // `0x535eb0`
    "BNIsBlocked",                 // `0x5364e0`
    "BNIsFriend",                  // `0x537950`
    "BNIsSelf",                    // `0x5378a0`
    "BNIsToonBlocked",             // `0x536a90`
    "BNLeaveConversation",         // `0x536030`
    "BNListConversation",          // `0x53a300`
    "BNRemoveFriend",              // `0x534ed0`
    "BNReportFriendInvite",        // `0x535700`
    "BNReportPlayer",              // `0x536e40`
    "BNRequestFOFInfo",            // `0x53a660`
    "BNSendConversationMessage",   // `0x536110`
    "BNSendFriendInvite",          // `0x535380`
    "BNSendFriendInviteByID",      // `0x535490`
    "BNSendWhisper",               // `0x53a030`
    "BNSetAFK",                    // `0x5357a0`
    "BNSetBlocked",                // `0x5365b0`
    "BNSetCustomMessage",          // `0x535920`
    "BNSetDND",                    // `0x535860`
    "BNSetFocus",                  // `0x535c60`
    "BNSetFriendNote",             // `0x534f80`
    "BNSetSelectedBlock",          // `0x5366a0`
    "BNSetSelectedFriend",         // `0x537510`
    "BNSetSelectedToonBlock",      // `0x536c50`
    "BNSetToonBlocked",            // `0x536b60`
];

/// Install the verbs on a target whose Lua API has them.
pub(super) fn install(lua: &Lua) -> mlua::Result<()> {
    let g = lua.globals();
    // `0x530ec0`: true only in connection states 3, 6 and 7.
    g.set("BNConnected", lua.create_function(|_, ()| Ok(false))?)?;
    // `0x537070` and `0x537010`.
    g.set("BNFeaturesEnabled", lua.create_function(|_, ()| Ok(false))?)?;
    g.set(
        "BNFeaturesEnabledAndConnected",
        lua.create_function(|_, ()| Ok(false))?,
    )?;
    // `0x534590`: total and online friends.
    g.set("BNGetNumFriends", lua.create_function(|_, ()| Ok((0, 0)))?)?;
    // `0x536400`, `0x535080`, `0x536890`.
    for name in [
        "BNGetNumBlocked",
        "BNGetNumFriendInvites",
        "BNGetNumBlockedToons",
    ] {
        g.set(name, lua.create_function(|_, ()| Ok(0))?)?;
    }
    // `0x5377c0` and `0x5376c0`: without a Real ID connection both return no value and set nothing.
    for name in ["BNGetMatureLanguageFilter", "BNSetMatureLanguageFilter"] {
        g.set(
            name,
            lua.create_function(|_, _: mlua::MultiValue| Ok(mlua::MultiValue::new()))?,
        )?;
    }
    // `0x537a00`: 12 only with a Real ID connection, else no value.
    g.set(
        "BNGetMaxPlayersInConversation",
        lua.create_function(|_, _: mlua::MultiValue| Ok(mlua::MultiValue::new()))?,
    )?;
    for name in ZERO {
        g.set(*name, lua.create_function(|_, _: mlua::MultiValue| Ok(0))?)?;
    }
    for name in NOTHING {
        g.set(
            *name,
            lua.create_function(|_, _: mlua::MultiValue| Ok(mlua::MultiValue::new()))?,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {

    use crate::script::UiScript;

    #[test]
    fn a_3_3_5a_client_without_a_battle_net_session_counts_nothing() {
        let ui = UiScript::new().unwrap();
        let (total, online): (i64, i64) = ui.eval("return BNGetNumFriends()").unwrap();
        assert_eq!((total, online), (0, 0));
        assert_eq!(ui.eval::<i64>("return BNGetNumBlocked()").unwrap(), 0);
        assert!(!ui.eval::<bool>("return BNConnected()").unwrap());
        assert!(!ui
            .eval::<bool>("return BNFeaturesEnabledAndConnected()")
            .unwrap());
        // `BNConversations.lua:3` calls it at file scope; without Real ID it answers nothing.
        assert_eq!(
            ui.eval::<i64>("return select('#', BNGetMaxPlayersInConversation())")
                .unwrap(),
            0
        );
    }

    /// RestedXP reads `BNGetInfo()`'s second value and shows "Offline" for none.
    #[test]
    fn a_verb_that_needs_a_session_answers_zero_or_nothing_without_one() {
        let ui = UiScript::new().unwrap();
        for name in super::ZERO {
            let answer: (i64, i64) = ui
                .eval(&format!("return select('#', {name}()), {name}()"))
                .unwrap();
            assert_eq!(answer, (1, 0), "{name}");
        }
        for name in super::NOTHING {
            let count: i64 = ui.eval(&format!("return select('#', {name}())")).unwrap();
            assert_eq!(count, 0, "{name}");
        }
        assert!(super::NOTHING.contains(&"BNGetInfo"));
    }
}
