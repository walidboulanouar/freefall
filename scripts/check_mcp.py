"""Check MCP discovery over stdio with the MSI's own Python. Never invoke a tool."""

import asyncio
import sys

from mcp import ClientSession, StdioServerParameters
from mcp.client.stdio import stdio_client


async def check() -> None:
    # The Start menu launcher prompts for a task and freefall-brain.cmd
    # always runs "serve". An MCP client needs the installed CLI directly.
    server = StdioServerParameters(command=sys.executable, args=["-I", "-B", "-m", "freefall.cli", "mcp"])
    async with asyncio.timeout(60), stdio_client(server) as streams, ClientSession(*streams) as session:
        await session.initialize()
        tools = (await session.list_tools()).tools

    # Allow new tools without making the smoke test depend on their count.
    missing = {"freefall_observe", "freefall_act", "freefall_run_task", "freefall_stop"} - {t.name for t in tools}
    if missing:
        raise RuntimeError(f"Missing MCP tools: {', '.join(sorted(missing))}")
    print(f"MCP tool discovery passed ({len(tools)} tools)")


if __name__ == "__main__":
    asyncio.run(check())
