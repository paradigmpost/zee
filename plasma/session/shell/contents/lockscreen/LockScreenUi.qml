// The lock screen itself, styled from zee's theme tokens (theme/, written by
// `zee export-theme` at install). The authenticator is kscreenlocker's
// PamAuthenticators (6.8): startAuthenticating() while shown, respond(password)
// when it prompts for a secret, then failed(kind) or succeeded().
import QtQuick
import QtQuick.Effects
import "theme"

Item {
    id: ui

    required property var authenticator
    property string userName
    property Item wallpaper
    property string notification

    // Unlocked: the greeter only exits when the authenticator agrees.
    signal quitRequested()

    // The line under the password field: a hint, PAM's messages, or an error.
    property string message
    property bool messageIsError: false
    // PAM succeeded without asking (no password set, or a fingerprint): unlock
    // on Enter or click rather than at once, so locking still means something.
    property bool unlockWithoutPassword: false

    function clearPassword() { password.text = "" }

    function show(text, isError) {
        if (!text) return
        message = text
        messageIsError = isError
    }

    function submit() {
        if (unlockWithoutPassword) {
            quitRequested()
            return
        }
        if (password.text.length === 0 || authenticator.busy) return
        message = ""
        authenticator.respond(password.text)
    }

    Component.onCompleted: {
        console.log("zee-lockscreen: ready")
        authenticator.startAuthenticating()
        password.forceActiveFocus()
    }

    Connections {
        target: ui.authenticator
        function onFailed(kind) {
            if (kind != 0) return  // a fingerprint or smartcard reader, not the password
            console.log("zee-lockscreen: failed")
            ui.show(qsTr("Wrong password"), true)
            ui.clearPassword()
            shake.restart()
            ui.authenticator.startAuthenticating()
        }
        function onSucceeded() {
            ui.authenticator.stopAuthenticating()
            if (ui.authenticator.hadPrompt) {
                ui.quitRequested()
            } else {
                ui.unlockWithoutPassword = true
                ui.message = ""
            }
        }
        function onInfoMessageChanged() { ui.show(ui.authenticator.infoMessage, false) }
        function onErrorMessageChanged() { ui.show(ui.authenticator.errorMessage, true) }
        function onPromptChanged() { ui.show(ui.authenticator.prompt, false) }
        function onPromptForSecretChanged() {
            console.log("zee-lockscreen: prompt")
            password.forceActiveFocus()
        }
    }

    // Keeps the authenticator going while the screen is locked (as Breeze's).
    Timer {
        interval: 1000
        repeat: true
        running: !ui.authenticator.unlocked
        onTriggered: ui.authenticator.startAuthenticating()
    }

    // Background: the wallpaper, blurred and dimmed, else the theme's background.
    Rectangle {
        anchors.fill: parent
        color: Tokens.background
    }
    Item {
        id: wallpaperHolder
        anchors.fill: parent
        function adopt() {
            if (ui.wallpaper) {
                ui.wallpaper.parent = wallpaperHolder
                ui.wallpaper.anchors.fill = wallpaperHolder
            }
        }
        Component.onCompleted: adopt()
        Connections {
            target: ui
            function onWallpaperChanged() { wallpaperHolder.adopt() }
        }
    }
    // Draws the wallpaper only through the blur (hideSource): a hidden holder
    // would leave the effect nothing to draw.
    ShaderEffectSource {
        id: wallpaperTexture
        sourceItem: wallpaperHolder
        hideSource: true
        visible: false
    }
    MultiEffect {
        anchors.fill: parent
        visible: ui.wallpaper !== null
        source: wallpaperTexture
        autoPaddingEnabled: false
        blurEnabled: true
        blurMax: 64
        blur: 1.0
    }
    Rectangle {
        anchors.fill: parent
        color: Tokens.background
        opacity: ui.wallpaper ? 0.7 : 0
    }

    // Clicks anywhere focus the field (or unlock, with no password to ask).
    MouseArea {
        anchors.fill: parent
        onClicked: ui.unlockWithoutPassword ? ui.quitRequested() : password.forceActiveFocus()
    }

    Column {
        id: clock
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottom: card.top
        anchors.bottomMargin: 48
        spacing: 4

        property date now: new Date()
        Timer {
            interval: 1000
            repeat: true
            running: true
            onTriggered: clock.now = new Date()
        }

        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: Qt.formatTime(clock.now, Qt.locale().timeFormat(Locale.ShortFormat))
            color: Tokens.text
            // Zed's mono face: IBM Plex Sans looks poor this large (plans/0001 §6).
            font.family: Tokens.monoFontFamily
            font.pixelSize: 88
            font.weight: Font.Light
        }
        Text {
            anchors.horizontalCenter: parent.horizontalCenter
            text: Qt.formatDate(clock.now, "dddd, MMMM d")
            color: Tokens.textMuted
            font.family: Tokens.uiFontFamily
            font.pixelSize: 18
        }
    }

    Rectangle {
        id: card
        anchors.centerIn: parent
        anchors.verticalCenterOffset: parent.height * 0.08
        width: 340
        height: cardContent.implicitHeight + 32
        radius: Tokens.radiusLg
        color: Tokens.elevatedSurface
        border.color: Tokens.borderVariant
        border.width: 1

        SequentialAnimation {
            id: shake
            loops: 1
            NumberAnimation { target: card; property: "anchors.horizontalCenterOffset"; to: -8; duration: 50 }
            NumberAnimation { target: card; property: "anchors.horizontalCenterOffset"; to: 8; duration: 70 }
            NumberAnimation { target: card; property: "anchors.horizontalCenterOffset"; to: -5; duration: 70 }
            NumberAnimation { target: card; property: "anchors.horizontalCenterOffset"; to: 0; duration: 50 }
        }

        Column {
            id: cardContent
            anchors.fill: parent
            anchors.margins: 16
            spacing: 8

            Text {
                text: ui.userName
                color: Tokens.text
                font.family: Tokens.uiFontFamily
                font.pixelSize: Tokens.uiFontSize
                font.weight: Font.Medium
                elide: Text.ElideRight
                width: parent.width
            }

            Rectangle {
                id: field
                width: parent.width
                height: 32
                radius: Tokens.radiusMd
                color: Tokens.editorBackground
                border.width: 1
                border.color: password.activeFocus ? Tokens.borderFocused : Tokens.borderVariant
                visible: !ui.unlockWithoutPassword

                TextInput {
                    id: password
                    anchors.fill: parent
                    anchors.leftMargin: 8
                    anchors.rightMargin: 8
                    verticalAlignment: TextInput.AlignVCenter
                    echoMode: TextInput.Password
                    passwordCharacter: "•"
                    color: Tokens.text
                    selectionColor: Tokens.elementSelected
                    font.family: Tokens.uiFontFamily
                    font.pixelSize: Tokens.uiFontSize
                    enabled: !ui.authenticator.busy
                    clip: true
                    Keys.onReturnPressed: ui.submit()
                    Keys.onEnterPressed: ui.submit()
                    Keys.onEscapePressed: ui.clearPassword()
                    onTextEdited: if (ui.messageIsError) ui.message = ""

                    Text {
                        anchors.verticalCenter: parent.verticalCenter
                        visible: password.text.length === 0
                        text: qsTr("Password")
                        color: Tokens.textPlaceholder
                        font: password.font
                    }
                }
            }

            Rectangle {
                id: unlockButton
                width: parent.width
                height: 32
                radius: Tokens.radiusMd
                visible: ui.unlockWithoutPassword
                color: unlockArea.containsMouse ? Tokens.elementHover : Tokens.elementBackground
                border.width: 1
                border.color: Tokens.borderVariant
                Text {
                    anchors.centerIn: parent
                    text: qsTr("Unlock")
                    color: Tokens.text
                    font.family: Tokens.uiFontFamily
                    font.pixelSize: Tokens.uiFontSize
                }
                MouseArea {
                    id: unlockArea
                    anchors.fill: parent
                    hoverEnabled: true
                    onClicked: ui.quitRequested()
                }
            }

            Text {
                width: parent.width
                text: ui.authenticator.busy ? qsTr("Unlocking…")
                    : ui.message !== "" ? ui.message
                    : ui.unlockWithoutPassword ? qsTr("Press Enter to unlock")
                    : qsTr("Enter your password to unlock")
                color: ui.messageIsError && ui.message !== "" && !ui.authenticator.busy ? Tokens.error : Tokens.textMuted
                font.family: Tokens.uiFontFamily
                font.pixelSize: 12
                wrapMode: Text.Wrap
            }
        }
    }

    Keys.onPressed: event => {
        if (ui.unlockWithoutPassword && (event.key === Qt.Key_Return || event.key === Qt.Key_Enter)) {
            ui.quitRequested()
            event.accepted = true
        }
    }

    Text {
        anchors.bottom: parent.bottom
        anchors.horizontalCenter: parent.horizontalCenter
        anchors.bottomMargin: 16
        visible: ui.notification !== ""
        text: ui.notification
        color: Tokens.textMuted
        font.family: Tokens.uiFontFamily
        font.pixelSize: 12
    }
}
