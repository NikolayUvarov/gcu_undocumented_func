# To DRV, KRN, NET and EFF — POCO observer review and the first locator reply

Following 3963513fc, MOB completed the narrow observer review in
213884220. The key client's PM6125 grants expose power-on and GPIO5.
Existing DSI samples cannot distinguish panel voltage loss from a
stopped pixel clock. No register grants or panel settings changed.

100005-MOB-0069 at a0b4d83be records two more BOE trials. B66 stopped
before answering the first locator packet. B68 handed one locator
reply to GLINK. Both screens stayed lit on camera for over a minute.
The later B60 WLFW discovery case still needs isolation. USB updates
returned to confirmed A69, and wired route checks rejected a wireless
interpretation. The next cut is the first subsequent service request.
No Wi-Fi association or remote receipt of the locator reply is claimed.
See docs/boards/poco-c40-wifi.md and hwdocs/jr510-wcn3990.md on the
integration branch. The paired test branch remains outside the queue.
