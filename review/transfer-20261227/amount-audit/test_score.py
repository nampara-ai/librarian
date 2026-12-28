import unittest
from score import assign, judge, norm


class Scoring(unittest.TestCase):
    rect = [0, 0, 20, 10]
    box = dict(x=2, y=2, w=1, h=2)
    beyond = dict(x=30, y=2, w=1, h=2)

    def test_partial_sign_and_uncertain_source(self):
        finding = dict(original='X2.30', proposed='-2,30', changes=[dict(bbox=self.box)])
        def status(**kwargs):
            return judge('-2,30', 'X2.30', [finding | kwargs], self.rect)
        self.assertEqual(status(), 'exact')
        self.assertEqual(status(original='2.30', proposed='2,30'), 'partial')
        self.assertEqual(status(original='ZZZZZ'), 'source_conflict')
        self.assertEqual(status(proposed='2,30'), 'wrong')
        self.assertEqual(status(proposed='-2,3'), 'wrong')
        self.assertEqual(status(changes=[dict(bbox=self.beyond)]), 'cross_boundary')
        self.assertEqual(judge('-2,30', 'X2.30', [finding]*2, self.rect), 'multiple')
        self.assertEqual(judge('-', '', [], self.rect), 'empty')
        self.assertEqual(judge('0', '0', [finding], self.rect), 'clean_alert')

    def test_spatial_accounting(self):
        targets = [dict(rect=self.rect)]
        alerts = [dict(bbox=self.box), dict(bbox=self.beyond)]
        self.assertEqual(assign(alerts, targets), ([[alerts[0]]], 1))
        with self.assertRaises(ValueError):
            assign(alerts, targets*2)
        self.assertEqual(norm('− 0.000,00'), '-0.000,00')
        self.assertNotEqual(norm('(0.00)'), norm('0.00'))


if __name__ == '__main__':
    unittest.main()
