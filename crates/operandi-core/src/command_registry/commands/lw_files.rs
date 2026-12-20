//! UIC-160, UIC-162, UIC-225. Each action writes a new file and leaves
//! the open document as it was (interchange/lw_files.rs).
use super::*;
use crate::interchange::lw_files::{ACTIONS, CHANNELS};

pub(super) const ENTRY:Entry=script("operandi.lwFile",Files,"Write a new LWO or LWS file from the open document. sceneCopy saves the selected original items' transform edits into a new LWSC 8 sibling of their shot; rigCopy does the same for bone and morph edits. sourceMaterialX exports an imported LWO3 material's archived network to a new .mtlx. bake writes one channel of the selected mesh's current material to a new PNG, in the background with background:true.")
.operandi().args(&[
    arg("action",ArgType::Choice(ACTIONS),N),
    arg("file",ArgType::Path,N),
    opt("shot",ArgType::Path,N,None),
    opt("material",TEXT,N,None),
    opt("uvMap",TEXT,N,None),
    opt("channel",ArgType::Choice(CHANNELS),N,None),
    opt("width",INT,N,None),
    opt("height",INT,N,None),
    opt("padding",INT,N,Some("0")),
    opt("imageRoot",ArgType::Path,N,None),
    opt("background",BOOL,N,Some("false")),
    opt("udim",INT,N,Some("0")),
]).example("operandi.lwFile action:sceneCopy shot:{/Shots/Take.lws} file:{/Shots/Take edit.lws}").side_effect();
