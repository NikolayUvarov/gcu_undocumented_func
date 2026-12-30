package os.mindcore.nitrogen.once;

import android.app.Activity;
import android.app.AlertDialog;
import android.graphics.Color;
import android.graphics.Typeface;
import android.graphics.drawable.GradientDrawable;
import android.os.Bundle;
import android.view.Gravity;
import android.view.ViewGroup.LayoutParams;
import android.widget.Button;
import android.widget.LinearLayout;
import android.widget.ScrollView;
import android.widget.TextView;

public final class Launcher extends Activity {
    private static final int INK = 0xff09131c, MINT = 0xff84e6c9;
    private TextView status;
    private Button go;
    private Ticket.Request shown;
    private boolean sent;
    private int dp(int n) { return Math.round(n * getResources().getDisplayMetrics().density); }

    private TextView line(LinearLayout stack, String text, int size, int color, int top) {
        TextView v = new TextView(this);
        v.setText(text);
        v.setTextSize(size);
        v.setTextColor(color);
        v.setLineSpacing(dp(4), 1);
        v.setPadding(0, dp(top), 0, 0);
        stack.addView(v, new LinearLayout.LayoutParams(LayoutParams.MATCH_PARENT, LayoutParams.WRAP_CONTENT));
        return v;
    }

    private final Runnable refresh = new Runnable() {
        @Override public void run() {
            shown = Ticket.active();
            boolean ready = shown != null && !shown.approved;
            if (ready) sent = false;
            boolean preview = ready && Ticket.PREVIEW.equals(shown.mode);
            boolean timer = ready && Ticket.TIMER.equals(shown.mode);
            boolean vector = ready && Ticket.VECTOR.equals(shown.mode);
            boolean init = ready && Ticket.INIT.equals(shown.mode);
            boolean kernel = ready && (init || vector || timer || Ticket.MILESTONE.equals(shown.mode));
            status.setText(ready ? (preview ? "Проверка связи с ПК. Телефон останется в Android."
                    : init ? "Проверка ядра и первой программы MIND из памяти. Оставьте USB подключённым. Рабочий стол не запустится."
                    : vector ? "Проверка прерываний таймера MIND. Экран может оставаться чёрным. Оставьте кабель подключённым."
                    : timer ? "Проверка таймера MIND из памяти. Экран может оставаться чёрным. Оставьте кабель подключённым."
                    : kernel ? "Пробный запуск ядра MIND из памяти. Экран может оставаться чёрным. Рабочий стол не запустится."
                    : "ПК готов запустить проверку контактов microSD из памяти. Это диагностический образ.")
                    : sent ? "Подтверждение отправлено. Результат проверки доступен на ПК."
                    : "Подключите телефон по USB и запустите программу на доверенном ПК.");
            go.setEnabled(ready);
            go.setAlpha(ready ? 1f : .48f);
            go.setText(!ready ? "Ожидание ПК" : preview ? "Проверить связь" : init ? "Проверить запуск MIND" : kernel ? "Запустить ядро MIND" : "Запустить проверку");
            go.postDelayed(this, 400);
        }
    };

    @Override protected void onCreate(Bundle saved) {
        super.onCreate(saved);
        getWindow().setStatusBarColor(INK);
        getWindow().setNavigationBarColor(INK);
        ScrollView screen = new ScrollView(this);
        screen.setFillViewport(true);
        screen.setBackgroundColor(INK);
        LinearLayout stack = new LinearLayout(this);
        stack.setOrientation(LinearLayout.VERTICAL);
        stack.setGravity(Gravity.CENTER_VERTICAL);
        stack.setPadding(dp(28), dp(28), dp(28), dp(32));
        screen.addView(stack);
        TextView brand = line(stack, "MIND CORE    /    MI MAX 3", 13, MINT, 0);
        brand.setTypeface(Typeface.MONOSPACE, Typeface.BOLD);
        line(stack, "Разовый запуск", 32, Color.WHITE, 24).setTypeface(Typeface.DEFAULT_BOLD);
        line(stack, "Android остаётся основной системой. Для разового запуска нужен компьютер с USB.", 17, 0xffb8cedc, 12);
        status = line(stack, "", 17, Color.WHITE, 38);
        go = new Button(this);
        go.setAllCaps(false);
        go.setTextColor(INK);
        go.setTextSize(17);
        go.setMinHeight(dp(56));
        go.setFilterTouchesWhenObscured(true);
        GradientDrawable fill = new GradientDrawable();
        fill.setCornerRadius(dp(16));
        fill.setColor(MINT);
        go.setBackground(fill);
        LinearLayout.LayoutParams params = new LinearLayout.LayoutParams(-1, -2);
        params.topMargin = dp(22);
        stack.addView(go, params);
        go.setOnClickListener(v -> confirm(shown));
        setContentView(screen);
    }

    private void confirm(Ticket.Request seen) {
        if (seen == null || seen != Ticket.active()) return;
        boolean preview = Ticket.PREVIEW.equals(seen.mode);
        boolean timer = Ticket.TIMER.equals(seen.mode);
        boolean vector = Ticket.VECTOR.equals(seen.mode);
        boolean init = Ticket.INIT.equals(seen.mode);
        boolean kernel = init || vector || timer || Ticket.MILESTONE.equals(seen.mode);
        AlertDialog dialog = new AlertDialog.Builder(this)
            .setTitle(preview ? "Проверить связь с ПК?" : kernel ? "Запустить ядро один раз?" : "Перезагрузить телефон?")
            .setMessage(preview ? "Проверка завершится в Android." :
                init ? "Сохраните работу. ПК один раз запустит ядро и первую программу MIND без прошивки. Экран может погаснуть. Оставьте кабель подключённым. Если через 100 секунд экран всё ещё чёрный, удерживайте питание до перезапуска." :
                vector ? "Сохраните работу и оставьте кабель подключённым. ПК один раз запустит ядро MIND из памяти без прошивки. Проверка прерываний займёт от 21 до 66 секунд. Если через 100 секунд экран останется чёрным, удерживайте питание для возврата в Android." :
                timer ? "Сохраните работу и оставьте кабель подключённым. ПК запустит ядро MIND из памяти для проверки таймера. Прошивки не будет. До перезапуска пройдёт от 18 до 60 секунд. Если через 90 секунд экран останется чёрным, удерживайте питание для возврата в Android." :
                kernel ? "Сохраните работу и оставьте кабель подключённым. ПК загрузит тестовое ядро через FASTBOOT без прошивки. Через 12 секунд после запуска таймера ядро запросит перезагрузку в Android. Если телефон зависнет, понадобится ручная перезагрузка." :
                "Сохраните работу. Телефон перейдёт в FASTBOOT для одной проверки microSD. Оставьте кабель подключённым.")
            .setNegativeButton("Отмена", null)
            .setPositiveButton(preview ? "Проверить" : "Перезагрузить", (d, w) -> {
                sent = Ticket.approve(seen);
                go.setEnabled(false);
            }).show();
        dialog.getButton(AlertDialog.BUTTON_POSITIVE).setFilterTouchesWhenObscured(true);
    }

    @Override protected void onResume() { super.onResume(); refresh.run(); }
    @Override protected void onPause() { go.removeCallbacks(refresh); super.onPause(); }
}
