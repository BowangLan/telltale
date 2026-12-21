import os
import unittest

from telltale import PanelError, Session


class SessionTest(unittest.TestCase):
    def test_live_round_trip(self):
        with Session(os.getenv("TELLTALE_BIN", "telltale")) as ui:
            ui.create("a", "chart", "Latency", unit=" ms", choices=["A", "B"])
            ui.append("a", 20)
            ui.update("a", 19)
            self.assertEqual(ui.inspect("a")["readings"], 2)
            self.assertIsNone(ui.inspect("a")["choice"])
            with self.assertRaises(ValueError):
                ui.append("a", "x" * 65536)
            with self.assertRaises(PanelError):
                ui.append("a", "bad")
            ui.close("a")
            with self.assertRaises(PanelError):
                ui.inspect("a")
        with self.assertRaises(PanelError):
            ui.inspect("a")


if __name__ == "__main__":
    unittest.main()
