package dev.assist.app

import android.app.Notification
import android.service.notification.NotificationListenerService
import android.service.notification.StatusBarNotification

/**
 * Passes notifications to the core, which keeps only those from the apps in
 * `[notifications] apps`. Android delivers them after the user allows notification access for
 * Assist in Settings. Ongoing ones (music, calls) and group summaries are skipped.
 */
class NotifyListener : NotificationListenerService() {
    override fun onNotificationPosted(posted: StatusBarNotification) {
        val notification = posted.notification ?: return
        if (posted.isOngoing || notification.flags and Notification.FLAG_GROUP_SUMMARY != 0) return
        val extras = notification.extras
        val title = extras.getCharSequence(Notification.EXTRA_TITLE)?.toString().orEmpty()
        val text = (extras.getCharSequence(Notification.EXTRA_BIG_TEXT)
            ?: extras.getCharSequence(Notification.EXTRA_TEXT))?.toString().orEmpty()
        (application as AssistApp).core.notified(posted.packageName, posted.key, title, text)
    }
}
