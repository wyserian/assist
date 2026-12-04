package dev.assist.app

import android.Manifest
import android.content.Intent
import android.content.pm.PackageManager
import android.media.projection.MediaProjectionManager
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.LocalActivity
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.compose.setContent
import androidx.activity.result.contract.ActivityResultContracts
import androidx.activity.enableEdgeToEdge
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.FilledIconButton
import androidx.compose.material3.FilledTonalIconButton
import androidx.compose.material3.Icon
import androidx.compose.material3.TextButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.VisualTransformation
import androidx.compose.ui.unit.dp

/** The chat screen: type or talk to the assistant, read its answers. */
class MainActivity : ComponentActivity() {
    private val core get() = (application as AssistApp).core

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            val colors = if (isSystemInDarkTheme()) darkColorScheme() else lightColorScheme()
            MaterialTheme(colorScheme = colors) {
                Surface(Modifier.fillMaxSize()) { Chat(core) }
            }
        }
        if (savedInstanceState == null) assist(intent)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        assist(intent)
    }

    /** Opened as the phone's assistant (long press on home, assistant gesture): start listening. */
    private fun assist(intent: Intent?) {
        if (intent?.action == Intent.ACTION_ASSIST && !core.listening) core.talk()
    }
}

@Composable
private fun Chat(model: Core) {
    var input by rememberSaveable { mutableStateOf("") }
    val list = rememberLazyListState()
    val prompt = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { answers ->
        answers.forEach { (permission, granted) -> model.permissionAnswered(permission, granted) }
    }
    LaunchedEffect(Unit) {
        for (permission in model.permissions) prompt.launch(arrayOf(permission))
    }
    val capture = rememberLauncherForActivityResult(ActivityResultContracts.StartActivityForResult()) { result ->
        Recordings.consentAnswered(result.resultCode, result.data)
    }
    val context = LocalContext.current
    LaunchedEffect(Unit) {
        for (ask in model.screenConsents) {
            capture.launch(context.getSystemService(MediaProjectionManager::class.java).createScreenCaptureIntent())
        }
    }
    val activity = LocalActivity.current
    LaunchedEffect(model.computer) {
        activity?.let { model.registerPush(it) }
    }
    LaunchedEffect(model.lines.size) {
        if (model.lines.isNotEmpty()) list.animateScrollToItem(model.lines.lastIndex)
    }
    val send = {
        val text = input.trim()
        if (text.isNotEmpty()) {
            model.send(text)
            input = ""
        }
    }
    Column(Modifier.fillMaxSize().safeDrawingPadding().imePadding().padding(12.dp)) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text("Listen for the wake word", Modifier.weight(1f))
            Switch(checked = model.handsFree, onCheckedChange = { model.toggleHandsFree() })
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            val computer = model.computer
            if (computer == null) {
                Text("No computer linked", Modifier.weight(1f))
                TextButton(onClick = { model.linking = true }) { Text("Link to computer") }
            } else {
                Text("Send to $computer", Modifier.weight(1f))
                Switch(checked = model.useComputer, onCheckedChange = { model.useComputer = it })
            }
        }
        LazyColumn(
            Modifier.weight(1f).fillMaxWidth(),
            state = list,
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            items(model.lines) { Bubble(it) }
        }
        if (model.confirming) {
            Row(Modifier.padding(bottom = 8.dp)) {
                Button(onClick = { model.confirmSpoken(true) }) { Text("Yes") }
                OutlinedButton(onClick = { model.confirmSpoken(false) }, Modifier.padding(start = 8.dp)) { Text("No") }
            }
        }
        val field = remember { MutableInteractionSource() }
        val colors = MaterialTheme.colorScheme
        Row(Modifier.padding(top = 12.dp), verticalAlignment = Alignment.CenterVertically) {
            // A BasicTextField so the field can be 48dp tall (OutlinedTextField's minimum is 56dp).
            BasicTextField(
                value = input,
                onValueChange = { input = it.take(MAX_INPUT) },
                modifier = Modifier.weight(1f),
                textStyle = MaterialTheme.typography.bodyLarge.copy(color = colors.onSurface),
                cursorBrush = SolidColor(colors.primary),
                singleLine = true,
                interactionSource = field,
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Send),
                keyboardActions = KeyboardActions(onSend = { send() }),
            ) { inner ->
                OutlinedTextFieldDefaults.DecorationBox(
                    value = input,
                    innerTextField = inner,
                    enabled = true,
                    singleLine = true,
                    visualTransformation = VisualTransformation.None,
                    interactionSource = field,
                    placeholder = { Text("Say something") },
                    contentPadding = OutlinedTextFieldDefaults.contentPaddingWithoutLabel(top = 12.dp, bottom = 12.dp),
                    container = {
                        OutlinedTextFieldDefaults.Container(
                            enabled = true,
                            isError = false,
                            interactionSource = field,
                            shape = CircleShape,
                            focusedBorderThickness = 1.dp,
                        )
                    },
                )
            }
            // One button: Send once there is text, otherwise the mic (Stop while listening).
            val button = Modifier.padding(start = 8.dp).size(48.dp)
            if (input.isNotBlank()) {
                FilledIconButton(onClick = send, modifier = button) {
                    Icon(painterResource(R.drawable.ic_send), contentDescription = "Send")
                }
            } else {
                FilledTonalIconButton(onClick = model::talk, modifier = button) {
                    if (model.listening) {
                        Icon(painterResource(R.drawable.ic_stop), contentDescription = "Stop listening")
                    } else {
                        Icon(painterResource(R.drawable.ic_mic), contentDescription = "Talk")
                    }
                }
            }
        }
    }
    if (model.linking) LinkDialog(model)
    if (model.offer.isNotEmpty()) {
        val files = model.offer.joinToString("\n") { "${it.name}: ${it.sizeMb} MB, licence ${it.licence}" }
        AlertDialog(
            onDismissRequest = { model.answerOffer(false) },
            title = { Text("Download models?") },
            text = { Text("Assist does this on the phone, offline, with these models:\n\n$files") },
            confirmButton = { TextButton(onClick = { model.answerOffer(true) }) { Text("Download") } },
            dismissButton = { TextButton(onClick = { model.answerOffer(false) }) { Text("Not now") } },
        )
    }
}

/** Pairing with a computer: scan the code `assist node pair` shows, or paste its text. */
@Composable
private fun LinkDialog(model: Core) {
    var code by rememberSaveable { mutableStateOf("") }
    var scanning by rememberSaveable { mutableStateOf(false) }
    val context = LocalContext.current
    val camera = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { granted ->
        scanning = granted
    }
    AlertDialog(
        onDismissRequest = { model.linking = false },
        title = { Text("Link to computer") },
        text = {
            Column {
                Text("On the computer run: assist node pair. Then scan the code or paste its text.")
                if (scanning) {
                    QrScanner(Modifier.fillMaxWidth().height(260.dp).padding(top = 8.dp)) {
                        scanning = false
                        model.pair(it)
                    }
                } else {
                    OutlinedTextField(
                        value = code,
                        onValueChange = { code = it.take(MAX_CODE) },
                        modifier = Modifier.fillMaxWidth().padding(top = 8.dp),
                        placeholder = { Text("assist-pair:...") },
                        singleLine = true,
                        shape = CircleShape,
                    )
                }
            }
        },
        confirmButton = {
            TextButton(enabled = code.isNotBlank(), onClick = { model.pair(code.trim()) }) { Text("Link") }
        },
        dismissButton = {
            TextButton(onClick = {
                if (context.checkSelfPermission(Manifest.permission.CAMERA) == PackageManager.PERMISSION_GRANTED) {
                    scanning = true
                } else {
                    camera.launch(Manifest.permission.CAMERA)
                }
            }) { Text("Scan") }
        },
    )
}

/** Longest pairing code accepted. */
private const val MAX_CODE = 200

@Composable
private fun Bubble(line: Line) {
    val colors = MaterialTheme.colorScheme
    val side = if (line.fromUser) Alignment.CenterEnd else Alignment.CenterStart
    Box(Modifier.fillMaxWidth(), contentAlignment = side) {
        Surface(
            color = if (line.fromUser) colors.primaryContainer else colors.surfaceVariant,
            shape = MaterialTheme.shapes.medium,
            modifier = Modifier.widthIn(max = 320.dp),
        ) {
            Text(line.text, Modifier.padding(horizontal = 12.dp, vertical = 8.dp))
        }
    }
}

/** Longest line the user can type. */
private const val MAX_INPUT = 500
