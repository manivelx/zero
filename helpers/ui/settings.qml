// The settings app. It reads and changes settings only through `zero`.
import QtQuick
import QtQuick.Window

Window {
    id: app

    width: 520
    height: 640
    minimumWidth: 460
    minimumHeight: 520
    visible: true
    title: "ZERO"
    color: "#0b0b0b"

    property var values: ({})

    function refresh() {
        const read = {}
        for (const line of bridge.run(["settings-list"]).split("\n")) {
            const at = line.indexOf("=")
            if (at > 0)
                read[line.slice(0, at)] = line.slice(at + 1)
        }
        values = read
    }
    function change(name, value) {
        bridge.run(["set", name, value])
        refresh()
    }

    Component.onCompleted: refresh()
    Timer { interval: 3000; repeat: true; running: app.active; onTriggered: app.refresh() }

    // A dot-matrix heading with a little room above it.
    component Section: Item {
        property alias text: heading.text
        width: heading.implicitWidth
        height: heading.implicitHeight + 8
        DotText { id: heading; y: 8; pitch: 2.5 }
    }

    component Choice: Rectangle {
        id: row
        property string label
        property string hint
        property string name
        property var options: []    // [shown, stored]
        width: parent.width
        height: content.implicitHeight + 24
        radius: 20
        color: "#161616"

        Column {
            id: content
            anchors { left: parent.left; right: parent.right; margins: 16
                      verticalCenter: parent.verticalCenter }
            spacing: 8
            Text { text: row.label; color: "#dedede"; font { family: "Inter"; pixelSize: 14 } }
            Text {
                width: parent.width
                visible: text !== ""
                text: row.hint
                wrapMode: Text.Wrap
                color: "#8a8a8a"
                font { family: "Inter"; pixelSize: 11 }
            }
            Flow {
                width: parent.width
                spacing: 8
                Repeater {
                    model: row.options
                    Rectangle {
                        required property var modelData
                        readonly property bool chosen: app.values[row.name] === modelData[1]
                        width: caption.implicitWidth + 24
                        height: 28
                        radius: 13
                        color: chosen ? "#d71921" : "transparent"
                        border.color: chosen ? "#d71921" : "#2a2a2a"
                        activeFocusOnTab: true
                        Accessible.role: Accessible.RadioButton
                        Accessible.name: row.label + " " + modelData[0]
                        Accessible.checked: chosen
                        Keys.onSpacePressed: app.change(row.name, modelData[1])
                        Keys.onReturnPressed: app.change(row.name, modelData[1])
                        Rectangle {
                            anchors { fill: parent; margins: -3 }
                            visible: parent.activeFocus
                            radius: 16
                            color: "transparent"
                            border.color: "#dedede"
                        }
                        Text {
                            id: caption
                            anchors.centerIn: parent
                            text: parent.modelData[0]
                            color: parent.chosen ? "#ffffff" : "#dedede"
                            font { family: "JetBrains Mono"; pixelSize: 11 }
                        }
                        MouseArea {
                            anchors.fill: parent
                            cursorShape: Qt.PointingHandCursor
                            onClicked: app.change(row.name, parent.modelData[1])
                        }
                    }
                }
            }
        }
    }

    Flickable {
        anchors.fill: parent
        anchors.margins: 20
        contentHeight: page.implicitHeight
        clip: true

        Column {
            id: page
            width: parent.width
            spacing: 12

            DotText { text: "ZERO"; pitch: 6 }
            Text {
                width: parent.width
                text: app.values.STATUS || "ZERO is not running"
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                color: "#8a8a8a"
                font { family: "JetBrains Mono"; pixelSize: 11 }
            }

            Section { text: "WAKING" }
            Choice {
                label: "Hold F8 for"
                name: "WAKE_HOLD_MS"
                options: [["1.5 s", "1500"], ["2 s", "2000"], ["2.5 s", "2500"], ["3 s", "3000"]]
            }
            Choice {
                label: "Awake at login"
                name: "START_AWAKE"
                options: [["No", "0"], ["Yes", "1"]]
            }
            Choice {
                label: "Go to sleep"
                name: "AWAKE_SECONDS"
                options: [["When told", "0"], ["After 10 min", "600"], ["After 1 hour", "3600"]]
            }

            Section { text: "HEY ZERO" }
            Choice {
                label: "Listen for the name"
                hint: "Uses a wired or USB microphone, never the headset."
                name: "WAKE_DEVICE"
                options: [["On", ""], ["Off", "off"]]
            }
            Choice {
                label: "Wakes"
                hint: "Easily catches more, and also wakes by mistake more often."
                name: "WAKE_THRESHOLD"
                options: [["Easily", "0.15"], ["Normally", "0.25"], ["Strictly", "0.4"]]
            }

            Section { text: "ANSWERS" }
            Choice {
                label: "Spoken replies"
                name: "REPLIES"
                options: [["On", "1"], ["Off", "0"]]
            }
            Choice {
                label: "Show"
                name: "OVERLAY"
                options: [["ZERO's pill", "1"], ["Notifications", "0"]]
            }

            Section { text: "HEADSET" }
            Text {
                width: parent.width
                text: app.values.HEADSET === "active"
                      ? "Long press wakes ZERO."
                      : "Off. Run scripts/headset.sh to turn the long press on."
                wrapMode: Text.Wrap
                color: "#dedede"
                font { family: "Inter"; pixelSize: 13 }
            }
        }
    }
}
