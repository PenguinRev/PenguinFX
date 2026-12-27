pub const MOJO_MAGIC: u32 = 0x3150_4851;
pub const MOJO_VERSION: u16 = 1;
pub const MOJO_HEADER_LEN: usize = 40;

pub const CMD_MAX: usize = 4096;
pub const MSG_MAX: usize = 65536;
pub const BODY_MAX: usize = 16 * 1024 * 1024;

pub const DEFAULT_BRIDGE_ADDR: &str = "127.0.0.1:8080";
pub const DEFAULT_SL_HOST: &str = "127.0.0.1";
pub const DEFAULT_SL_PORT: u16 = 3000;
pub const DEFAULT_SL_WS_PORT: u16 = 3001;

pub const RET_OK: i32 = 0;
pub const RET_UNAUTHORIZED: i32 = 1401;
pub const RET_UNKNOWN_ACTION: i32 = 1404;
pub const RET_NOT_IMPLEMENTED: i32 = 1405;
pub const RET_BACKEND: i32 = 1500;

pub const SEND_MSG_CMD: &str = "MessageSvc.PbSendMsg";
pub const OLPUSH_CMD: &str = "trpc.msg.olpush.OlPushService.MsgPush";
