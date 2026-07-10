//! Handler rmcp do servidor: registro de tools/resources/prompts.
//!
//! Task 1 (spike): servidor hello-world com a tool `ping`, validando a API do
//! rmcp 2.2.0 (macros `tool`/`tool_router`/`tool_handler`, `ServerHandler`,
//! transporte in-process). O servidor real substitui isto no Task 4.

use rmcp::{
    ServerHandler,
    handler::server::router::tool::ToolRouter,
    model::{Implementation, ServerCapabilities, ServerInfo},
    tool, tool_handler, tool_router,
};

#[derive(Clone)]
pub struct CartoServer {
    #[expect(dead_code, reason = "a macro tool_handler acessa este campo")]
    tool_router: ToolRouter<Self>,
}

#[tool_router]
impl CartoServer {
    pub fn new_for_test() -> Self {
        Self {
            tool_router: Self::tool_router(),
        }
    }

    #[tool(description = "Health check")]
    async fn ping(&self) -> String {
        "pong".into()
    }
}

#[tool_handler]
impl ServerHandler for CartoServer {
    fn get_info(&self) -> ServerInfo {
        let mut info = ServerInfo::new(ServerCapabilities::builder().enable_tools().build())
            .with_instructions("spike");
        // `Implementation` é non_exhaustive: mutar campos de um valor base.
        let mut imp = Implementation::from_build_env();
        imp.name = "cartoengram".into();
        imp.version = env!("CARGO_PKG_VERSION").into();
        info.server_info = imp;
        info
    }
}
