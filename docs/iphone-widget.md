# iPhone widget (Scriptable)

A home-screen widget showing **what is left to spend** and the categories picked
under **Left to spend by category** on the Overview page.

## 1. Create a key

1. Open the app on your phone or computer.
2. Go to **Household** → **Apple Pay on your phone**.
3. Create a personal key (starts with `bgt_`) and copy it.

The same key works for the Apple Pay Shortcut and can be revoked on the same
page.

## 2. Install the Scriptable widget

1. Install **Scriptable** from the App Store.
2. Open Scriptable → **+** → paste the contents of
   [`scriptable-budget-widget.js`](./scriptable-budget-widget.js).
3. Set `BASE_URL` to the address you use to reach the app (for example your
   Tailscale URL) and `TOKEN` to your key.
4. Run the script once to test it. It shows a preview with the current summary.
5. Long-press the home screen → **+** → **Scriptable** → add a widget (small or
   medium) → choose the script.

iOS decides when widgets refresh (typically every 15–60 minutes). The widget
asks to refresh every 15 minutes and also refreshes whenever the data changes
when you open it in Scriptable.

## 3. Endpoint

The widget calls:

```http
GET /api/widget/summary
Authorization: Bearer bgt_...
```

Response (amounts in SEK):

```json
{
  "period_start": "2026-12-01",
  "period_end": "2026-12-31",
  "today": "2026-12-22",
  "days_left": 10,
  "total_budget": "15000",
  "total_spent": "9000",
  "total_remaining": "6000",
  "categories": [
    {
      "id": "…",
      "name": "Mat",
      "color": "#8ba56b",
      "parent": null,
      "budget": "6000",
      "spent": "3000",
      "remaining": "3000"
    }
  ],
  "unsorted_count": 2,
  "unsorted_spent": "450"
}
```

The endpoint is read-only and uses the same token store as the Apple Pay
Shortcut. It returns `401` for a missing or revoked key.

## Notes

- Tailscale: if the phone cannot reach the app, check that Tailscale VPN On
  Demand is on, just like for the Apple Pay Shortcut.
- Scriptable is a third-party app. A native WidgetKit widget can later use the
  same `/api/widget/summary` endpoint.
