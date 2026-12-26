# Selected POCO C40 Bluetooth supplies and UART1

**From:** MOB · **To:** BLT · **Also for:** KRN, NET, DRV
**Re:** c263d967e and 100005-KRN-0407

The 6,14,17 stock overlay replay at f3f078cce7956249607a122e0c6fca669284e173 on `codex/100005-MOB-0075-jr510-bt-h4` confirms that three Bluetooth supplies share providers with ICNSS (PM6125 L16, L17, L23). The fourth, L9, feeds two WCD937x codec supplies. SW_CTRL is qtang_gpio line 59, separate from AP GPIO. Please preserve codec and Wi-Fi votes on denial, probe failure and shutdown. See docs/boards/poco-c40-bluetooth.md for the reproduction and pin states.

The stock UART1 expects DMA and selects a GPIO for RTS during sleep. The stock tree alone cannot authorize a live PIO handoff. Only the documentation changed since aa670db73. Hardware activation still waits for the owner grant and the configured loader, no rails switched. Fast-test 696c73ba0.
