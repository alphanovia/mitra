#!/usr/bin/env python3
"""A checker for Mitra: reads a compose file at a key path and prints
what it saw, one `mitra:` line each.

    python3 checks/compose.py FILE PLACE ITEM

No YAML library: it reads the small subset compose files use here
(nested keys by indentation, `- item` lists, scalars)."""
import sys


def load(text):
    """Nested dicts and lists from indented YAML lines."""
    root = {}
    stack = [(-1, root)]
    lines = [l for l in text.splitlines() if l.strip() and not l.strip().startswith("#")]
    for i, line in enumerate(lines):
        indent = len(line) - len(line.lstrip())
        body = line.strip()
        while stack[-1][0] >= indent:
            stack.pop()
        holder = stack[-1][1]
        if body.startswith("- "):
            holder.append(body[2:].strip().strip('"'))
            continue
        key, _, value = body.partition(":")
        value = value.strip().strip('"')
        if value:
            holder[key] = value
            continue
        nxt = lines[i + 1].strip() if i + 1 < len(lines) else ""
        holder[key] = [] if nxt.startswith("- ") else {}
        stack.append((indent, holder[key]))
    return root


def main():
    file, place, item = sys.argv[1], sys.argv[2], sys.argv[3]
    node = load(open(file).read())
    for key in [k for k in place.split("/") if k]:
        if not isinstance(node, dict) or key not in node:
            print(f"mitra: missing no key `{key}` in {file}")
            return
        node = node[key]
    ports = node.get("ports", [])
    if ports:
        print(f"mitra: row {item}::port () -> {ports[0].split(':')[0]}")
    print(f"mitra: row {item}::replicas () -> {node.get('deploy', {}).get('replicas', 1)}")
    restart = node.get("restart", "no")
    print(f'mitra: row {item}::restart () -> "{restart}"')
    if restart in ("always", "unless-stopped", "on-failure"):
        print(f"mitra: holds {item}::restarts")
    else:
        print(f"mitra: fails {item}::restarts restart is `{restart}`")


main()
