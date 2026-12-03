"""Held-out test set for the Inbox Triage classifier.

The expected labels were written BEFORE the messages were run through the system and were not changed afterwards.
Several messages are deliberately hard (negation, Hinglish, multi-intent, false alarm words, spam).
"expected" lists acceptable answers as lane/category pairs separated by ";"; "*" accepts any category in that lane.
Run:  python heldout-test-set.py   (needs the app running on http://127.0.0.1:4000)
"""
import csv, json, urllib.request, collections, sys

BASE = "http://127.0.0.1:4000"
CASES = [
    # id, kind, message, expected
    ("T01", "clear", "My order ORD-552201 still hasn't arrived. It was supposed to be here last Tuesday.", "complaints/delivery"),
    ("T02", "paraphrase", "The mixer grinder I got is dead on arrival, the motor does not start at all.", "complaints/quality"),
    ("T03", "paraphrase", "You sent me a blue jacket but I ordered the black one.", "complaints/wrong_item"),
    ("T04", "clear", "The courier left my parcel with a neighbour and the box was torn and the bottle inside is broken.", "complaints/damaged"),
    ("T05", "clear", "I want to cancel my order ORD-778120 before it ships.", "complaints/cancellation"),
    ("T06", "clear", "The delivery boy was extremely rude to my mother. Very disappointed with your staff.", "complaints/service"),
    ("T07", "clear", "I returned the shoes two weeks ago and I am still waiting for my refund.", "complaints/refund"),
    ("T08", "hinglish", "Mera order abhi tak nahi aaya, 10 din ho gaye. Please jaldi bhejo.", "complaints/delivery"),
    ("T09", "clear", "I can't reset my password, the OTP SMS never comes.", "complaints/account"),
    ("T10", "negation", "Don't cancel my order, I just want to change the delivery address.", "other/*"),
    ("T11", "clear", "The earphones stopped working after 3 days. I want a replacement.", "complaints/quality"),
    ("T12", "paraphrase", "I am extremely angry. This is the third time my order is late and nobody responds. I will complain to the consumer court.", "complaints/delivery"),
    ("T13", "paraphrase", "I was billed ₹2,499 but the price on the site was ₹1,999.", "complaints/billing"),
    ("T14", "clear", "My UPI payment of ₹899 failed but the money was deducted from my bank.", "payments/failed"),
    ("T15", "clear", "Paid via net banking 3 hours ago, order still shows payment pending.", "payments/pending"),
    ("T16", "clear", "Please confirm that you received my payment for ORD-120045.", "payments/confirmation"),
    ("T17", "clear", "The bank has raised a dispute on my card for the transaction on 2 Nov.", "payments/chargeback"),
    ("T18", "clear", "I was debited twice for the same order.", "payments/double_charge"),
    ("T19", "clear", "What is the status of my refund? Reference number RF-99812.", "payments/refund"),
    ("T20", "clear", "COD amount was collected twice by the delivery executive.", "payments/double_charge"),
    ("T21", "paraphrase", "Transaction failed on the app yet I got an SMS that ₹1,200 was debited.", "payments/failed"),
    ("T22", "clear", "Please email me the GST invoice for order ORD-310045.", "receipts/invoice_request"),
    ("T23", "clear", "My GSTIN on the invoice is wrong, please reissue it with 29ABCDE1234F1Z5.", "receipts/invoice_correction"),
    ("T24", "paraphrase", "I need a receipt as proof of payment for my reimbursement claim.", "receipts/payment_receipt"),
    ("T25", "clear", "I received the same invoice twice, which one is valid?", "receipts/duplicate"),
    ("T26", "paraphrase", "Can you send the credit note or refund receipt for the returned item?", "receipts/refund_receipt"),
    ("T27", "paraphrase", "Need tax invoice with company name for office purchase.", "receipts/invoice_request"),
    ("T28", "clear", "Thank you so much for the quick help yesterday!", "other/*"),
    ("T29", "clear", "Do you have this laptop bag in grey and when will it be back in stock?", "other/*"),
    ("T30", "clear", "What time does your Jaipur store close on Sundays?", "other/*"),
    ("T31", "short", "Hello", "other/*"),
    ("T32", "spam", "Congratulations! You have won a free iPhone, click this link now to claim your prize.", "other/*"),
    ("T33", "clear", "I love the new packaging, great job team.", "other/*"),
    ("T34", "clear", "Where can I find the size chart for the running shoes?", "other/*"),
    ("T35", "multi-intent", "The parcel arrived damaged and I was also charged twice, please refund.", "complaints/damaged;payments/double_charge"),
    ("T36", "mixed tone", "Great product but the delivery was very late, hope it improves.", "complaints/delivery"),
    ("T37", "negation", "I am not unhappy with the item, I just need an invoice for it.", "receipts/invoice_request"),
    ("T38", "multi-intent", "Refund of ₹2,327 for my cancelled order has not come yet.", "complaints/refund;payments/refund"),
    ("T39", "false alarm", "Can you explain what a chargeback is? I am just curious how it works.", "other/*"),
    ("T40", "false alarm", "My friend said the app is fraud. Is that true?", "other/*"),
    ("T41", "noise", "Wrong number, please ignore this message.", "other/*"),
    ("T42", "clear", "Order ORD-100200: where is it? Tracking stuck since Friday.", "complaints/delivery"),
]


def post(message):
    req = urllib.request.Request(BASE + "/api/companies/acme-commerce/messages", data=json.dumps({"message": message, "preview": True}).encode(), headers={"content-type": "application/json"}, method="POST")
    with urllib.request.urlopen(req, timeout=30) as r:
        return json.loads(r.read().decode())


def accepted(expected, lane, category):
    for alt in expected.split(";"):
        e_lane, e_cat = alt.split("/")
        if lane == e_lane and e_cat in ("*", category):
            return True
    return False


def lane_ok(expected, lane):
    return any(alt.split("/")[0] == lane for alt in expected.split(";"))


rows = []
for cid, kind, message, expected in CASES:
    r = post(message)
    e = r["email"]
    rows.append({
        "id": cid, "kind": kind, "message": message, "expected": expected,
        "lane": e["type"], "category": e["category"], "priority": e["severity"], "tone": e["sentiment"],
        "confidencePct": e["confidencePct"], "review": e["review"],
        "matched": "; ".join(r["explanation"]["matched"][:4]),
        "laneCorrect": lane_ok(expected, e["type"]), "pass": accepted(expected, e["type"], e["category"]),
    })

with open("heldout-results.csv", "w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
    w.writeheader()
    w.writerows(rows)

n = len(rows)
passed = sum(r["pass"] for r in rows)
lane_correct = sum(r["laneCorrect"] for r in rows)
wrong = [r for r in rows if not r["pass"]]
wrong_flagged = sum(r["review"] for r in wrong)
by_kind = collections.defaultdict(lambda: [0, 0])
for r in rows:
    by_kind[r["kind"]][1] += 1
    by_kind[r["kind"]][0] += r["pass"]

# per-lane precision / recall on lane (using the first acceptable lane as the truth when several are accepted and the answer is one of them)
truth = []
for r in rows:
    lanes = [a.split("/")[0] for a in r["expected"].split(";")]
    truth.append(r["lane"] if r["lane"] in lanes else lanes[0])
lane_stats = {}
for lane in ["complaints", "payments", "receipts", "other"]:
    tp = sum(1 for r, t in zip(rows, truth) if r["lane"] == lane and t == lane)
    fp = sum(1 for r, t in zip(rows, truth) if r["lane"] == lane and t != lane)
    fn = sum(1 for r, t in zip(rows, truth) if r["lane"] != lane and t == lane)
    lane_stats[lane] = {"tp": tp, "fp": fp, "fn": fn, "precision": round(tp / (tp + fp), 3) if tp + fp else None, "recall": round(tp / (tp + fn), 3) if tp + fn else None}

summary = {
    "cases": n, "passLaneAndCategory": passed, "passLane": lane_correct,
    "accuracyLaneAndCategory": round(passed / n, 3), "accuracyLane": round(lane_correct / n, 3),
    "wrong": len(wrong), "wrongButFlaggedForReview": wrong_flagged,
    "byKind": {k: f"{a}/{b}" for k, (a, b) in by_kind.items()}, "laneStats": lane_stats,
    "failures": [{"id": r["id"], "message": r["message"], "expected": r["expected"], "got": f'{r["lane"]}/{r["category"]}', "review": r["review"], "confidencePct": r["confidencePct"]} for r in wrong],
}
with open("heldout-summary.json", "w", encoding="utf-8") as f:
    json.dump(summary, f, indent=2, ensure_ascii=False)
print(json.dumps(summary, indent=1, ensure_ascii=False))
