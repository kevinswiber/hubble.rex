import unittest
from rex_pipeline_summary import power_minute


def record(first=True, last=True):
    def reading(source, when, count, total):
        return {"battery": {"ExternalConnected": source, "UpdateTime": when,
                            "SystemLoadAccumulatorCount": count, "AccumulatedSystemLoad": total}}

    return {"meta": {"minute_from": 100},
            "readings": [reading(first, 100, 200, 4000000), reading(last, 160, 260, 4900000)]}


class PowerTest(unittest.TestCase):
    def test_single_source(self):
        self.assertEqual(power_minute(record()), ("ac", 15))
        self.assertEqual(power_minute(record(False, False)), ("battery", 15))

    def test_unplug_and_reconnect(self):
        data = record()
        data["readings"].insert(1, record(False, False)["readings"][0])
        self.assertEqual(power_minute(data), ("transition", None))

    def test_missing_and_stale_counters(self):
        data = record()
        data["readings"][1]["battery"].pop("ExternalConnected")
        self.assertEqual(power_minute(data), ("unknown", None))
        data = record()
        data["readings"][1]["battery"]["SystemLoadAccumulatorCount"] = 200
        self.assertEqual(power_minute(data), ("ac", None))
        data = record()
        del data["meta"]["minute_from"]
        self.assertEqual(power_minute(data), ("ac", None))
