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



import time

def api(path, payload=None, method="POST"):
    req = urllib.request.Request(BASE + path, data=json.dumps(payload).encode() if payload is not None else None, headers={"content-type": "application/json"}, method=method)
    with urllib.request.urlopen(req, timeout=60) as r:
        return json.loads(r.read().decode())


def accepted(expected, lane, category):
    for alt in expected.split(";"):
        e_lane, e_cat = alt.split("/")
        if lane == e_lane and e_cat in ("*", category):
            return True
    return False


def lane_ok(expected, lane):
    return any(alt.split("/")[0] == lane for alt in expected.split(";"))


MODE = sys.argv[1] if len(sys.argv) > 1 else "fallback"   # fallback = ask when unsure, always = ask for every message
SUFFIX = "ai" if MODE == "fallback" else MODE
before = api("/api/ai", method="GET")
api("/api/ai/config", {"mode": MODE})
rows = []
try:
    for cid, kind, message, expected in CASES:
        r = api("/api/companies/acme-commerce/messages", {"message": message, "preview": True})
        e = r["email"]
        asked = e["aiModel"] is not None
        rows.append({
            "id": cid, "kind": kind, "message": message, "expected": expected,
            "lane": e["type"], "category": e["category"], "decidedBy": e["classifiedBy"], "aiAsked": asked,
            "aiConfidencePct": round(e["aiConfidence"] * 100) if e["aiConfidence"] is not None else "",
            "confidencePct": e["confidencePct"], "review": e["review"], "note": e["aiNote"] or "",
            "laneCorrect": lane_ok(expected, e["type"]), "pass": accepted(expected, e["type"], e["category"]),
        })
        time.sleep(3.3)  # the app allows 20 AI calls a minute; any message may need one, so pace every request
finally:
    api("/api/ai/config", {"mode": before["mode"]})
after = api("/api/ai", method="GET")

with open(f"heldout-results-{SUFFIX}.csv", "w", newline="", encoding="utf-8") as f:
    w = csv.DictWriter(f, fieldnames=list(rows[0].keys()))
    w.writeheader()
    w.writerows(rows)

rules_only = {r["id"]: r for r in csv.DictReader(open("heldout-results.csv", encoding="utf-8"))}
n = len(rows)
passed = sum(r["pass"] for r in rows)
asked = [r for r in rows if r["aiAsked"]]
fixed = [r["id"] for r in rows if r["pass"] and rules_only[r["id"]]["pass"] == "False"]
broken = [r["id"] for r in rows if not r["pass"] and rules_only[r["id"]]["pass"] == "True"]
changed = [r["id"] for r in rows if r["decidedBy"] == "ai"]
wrong = [r for r in rows if not r["pass"]]
summary = {
    "cases": n, "passLaneAndCategory": passed, "accuracyLaneAndCategory": round(passed / n, 3),
    "passLane": sum(r["laneCorrect"] for r in rows), "rulesOnlyPass": sum(1 for r in rules_only.values() if r["pass"] == "True"),
    "aiAsked": len(asked), "aiChangedTheResult": changed, "fixedByAi": fixed, "brokenByAi": broken,
    "wrong": len(wrong), "wrongButFlaggedForReview": sum(r["review"] for r in wrong),
    "usageAfter": after.get("usage"), "modeRestoredTo": after["mode"],
    "failures": [{"id": r["id"], "message": r["message"], "expected": r["expected"], "got": f'{r["lane"]}/{r["category"]}', "decidedBy": r["decidedBy"], "review": r["review"], "note": r["note"]} for r in wrong],
}
with open(f"heldout-summary-{SUFFIX}.json", "w", encoding="utf-8") as f:
    json.dump(summary, f, indent=2, ensure_ascii=False)
print(json.dumps(summary, indent=1, ensure_ascii=False))
