"""Local stdio MCP adapter. All tools share one private viewer per host process."""
import os
from contextlib import asynccontextmanager
from typing import Any, Literal

from mcp.server.fastmcp import Context, FastMCP

from . import Session

View = Literal["chart", "text", "table", "rows", "bar", "ring", "gauge"]


@asynccontextmanager
async def lifespan(_server):
    with Session(os.getenv("TELLTALE_BIN", "telltale")) as session:
        yield session


server = FastMCP("Telltale", lifespan=lifespan)


def panels(ctx: Context) -> Session:
    return ctx.request_context.lifespan_context


@server.tool()
def create_panel(
    ctx: Context,
    panel_id: str,
    title: str,
    view: View,
    choices: list[str] | None = None,
    unit: str = "",
    maximum: float | None = None,
) -> dict[str, Any]:
    """Create a session-local panel. Optional buttons collect one preference, never authorization."""
    return panels(ctx).create(panel_id, view, title, choices=choices, unit=unit, max=maximum)


@server.tool()
def append_reading(ctx: Context, panel_id: str, value: str | float) -> dict[str, Any]:
    """Append one numeric sample or line of text to a panel you created."""
    return panels(ctx).append(panel_id, value)


@server.tool()
def replace_reading(ctx: Context, panel_id: str, value: str | float) -> dict[str, Any]:
    """Replace a panel's data. For a comparison use a table with tab-separated columns."""
    return panels(ctx).update(panel_id, value)


@server.tool()
def inspect_panel(ctx: Context, panel_id: str) -> dict[str, Any]:
    """Read status and an explicit zero-based choice. Null means no selection. Never infer consent."""
    return panels(ctx).inspect(panel_id)


@server.tool()
def close_panel(ctx: Context, panel_id: str) -> dict[str, Any]:
    """Dismiss a panel owned by this session."""
    return panels(ctx).close(panel_id)


def main():
    server.run(transport="stdio")


if __name__ == "__main__":
    main()
