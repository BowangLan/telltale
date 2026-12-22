"""Exercise MCP negotiation and tools through stdio, including the real Rust viewer."""
import asyncio
import os
from pathlib import Path
import sys

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


async def exercise():
    params = StdioServerParameters(
        command=sys.executable,
        args=["-m", "telltale.agent"],
        env={
            "PYTHONPATH": str(Path(__file__).resolve().parent),
            "TELLTALE_BIN": os.getenv("TELLTALE_BIN", "telltale"),
        },
    )
    async with stdio_client(params) as (reader, writer):
        async with ClientSession(reader, writer) as client:
            await client.initialize()
            assert {t.name for t in (await client.list_tools()).tools} == {
                "create_panel", "append_reading", "replace_reading", "inspect_panel", "close_panel"
            }

            async def call(tool, **args):
                result = await client.call_tool(tool, {"panel_id": "timing", **args})
                assert not result.isError, result
                return result.structuredContent

            await call("create_panel", title="Benchmarks", view="table", choices=["Base", "New"])
            await call("replace_reading", value="Base\t98ms\nNew\t81ms")
            await call("append_reading", value="Median\t90ms")
            state = await call("inspect_panel")
            assert state["choice"] is None and state["readings"] == 2
            await call("close_panel")
            result = await client.call_tool("inspect_panel", {"panel_id": "timing"})
            assert result.isError


if __name__ == "__main__":
    asyncio.run(asyncio.wait_for(exercise(), 20))
