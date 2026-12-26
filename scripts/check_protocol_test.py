from __future__ import annotations

import json
from pathlib import Path
import unittest

from check_protocol import (
    METHODS_SCHEMA,
    PROTOCOL_RS,
    check_protocol,
    extract_rust_methods,
    extract_schema_roots,
    schema_root_for,
)


ROOT = Path(__file__).resolve().parent.parent
R3_METHODS = ["server.info", "session.attach", "session.detach", "session.lease"]
MEMORY_METHODS = ["memory.list", "memory.read", "memory.write", "memory.delete"]


def read_repo(file: str) -> str:
    return (ROOT / file).read_text(encoding="utf-8")


class CheckProtocolTests(unittest.TestCase):
    def test_rust_protocol_matches_schema(self) -> None:
        self.assertEqual(check_protocol(read_repo)["failures"], [])

    def test_method_dropped_from_schema_is_reported(self) -> None:
        def read(file: str) -> str:
            text = read_repo(file)
            if file != METHODS_SCHEMA:
                return text
            schema = json.loads(text)
            del schema["$defs"]["sessionCreateParams"]
            return json.dumps(schema)

        failures = check_protocol(read)["failures"]
        self.assertTrue(any(failure["id"] == "method-unschematized" for failure in failures))

    def test_method_added_to_rust_without_schema_entry_is_reported(self) -> None:
        def read(file: str) -> str:
            text = read_repo(file)
            if file != PROTOCOL_RS:
                return text
            return text.replace(
                "pub mod methods {",
                'pub mod methods {\n    pub const KL_TEST_ONLY: &str = "kl.test.only";',
            )

        failures = check_protocol(read)["failures"]
        self.assertTrue(any(failure["id"] == "method-unschematized" for failure in failures))

    def test_r3_and_memory_methods_are_in_schema(self) -> None:
        rust_methods = extract_rust_methods(read_repo(PROTOCOL_RS))
        schema = json.loads(read_repo(METHODS_SCHEMA))
        schema_roots = set(extract_schema_roots(schema))
        self.assertIsNotNone(rust_methods)
        for method in [*R3_METHODS, *MEMORY_METHODS]:
            self.assertIn(method, rust_methods)
            self.assertIn(schema_root_for(method), schema_roots, f"{method} missing from {METHODS_SCHEMA}")


if __name__ == "__main__":
    unittest.main()