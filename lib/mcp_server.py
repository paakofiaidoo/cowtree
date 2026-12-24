"""The MCP server is now `bin/cowtree mcp`. This file stays because MCP settings of agents point to it.
Register: claude mcp add cowtree -- /path/to/cowtree/bin/cowtree mcp
"""
import os

core = os.path.join(os.path.dirname(os.path.realpath(__file__)), "..", "bin", "cowtree-core")
try:
    os.execv(core, [core, "mcp"])
except OSError as e:
    raise SystemExit("cowtree: cowtree-core is not built: run ./install.sh (%s)" % e)
