"""Only the reviewed sys-only va_list spelling is target dependent."""
from pathlib import Path
import runpy
import unittest

api = runpy.run_path(str(Path(__file__).resolve().parents[1] / "check-widget-api.py"))
MAC = "lv_label_set_text_vfmt(* mut lv_obj_t, * const cty :: c_char, va_list) -> () | sys-only (unsupported type)\n"
LINUX = MAC.replace("va_list", "* mut __va_list_tag")


class WidgetInventory(unittest.TestCase):
    def test_reviewed_target_spelling(self):
        canonical = api["canonical_row"]
        self.assertEqual(canonical(LINUX, "x86_64-unknown-linux-gnu"), MAC)
        self.assertEqual(canonical(MAC, "aarch64-apple-darwin"), MAC)
        self.assertEqual(canonical(LINUX, "aarch64-apple-darwin"), LINUX)

    def test_unreviewed_changes_remain_visible(self):
        for edit in ("* mut", "lv_label_set_text_vfmt", "c_char", "sys-only", "unsupported type", "-> ()"):
            with self.subTest(edit=edit):
                changed = LINUX.replace(edit, "changed")
                self.assertEqual(api["canonical_row"](changed, "x86_64-unknown-linux-gnu"), changed)
