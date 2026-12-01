import QtQuick

import LumenFrontend
import Maia.Files

// Status bar: the number of items, the selection with its size, what is being opened (until its
// application has the keyboard), the progress of the jobs (copy, move, the Recycle Bin: the oldest
// one, and how many more), and quick switches of the view
Item {
    id: status

    required property var explorer
    readonly property var tab: explorer.currentTab

    implicitHeight: 28

    Row {
        x: Theme.spacingL
        anchors.verticalCenter: parent.verticalCenter
        spacing: Theme.spacingM

        LText {
            text: !status.tab || !status.tab.isFolder && !status.tab.searching && !status.tab.inTrash ? ""
                : status.explorer.itemCount(status.tab.count)
            font.pixelSize: Theme.fontCaption
            color: Theme.textSecondary
        }

        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: 1
            height: 12
            color: Theme.divider
            visible: selectionLabel.visible
        }

        LText {
            id: selectionLabel

            visible: status.tab !== null && status.tab.selectedCount > 0
            text: {
                if (!visible)
                    return ""
                const count = status.explorer.selectedCount(status.tab.selectedCount)
                return status.tab.selectedSize > 0 ? count + "   " + Explorer.formatSize(status.tab.selectedSize) : count
            }
            font.pixelSize: Theme.fontCaption
            color: Theme.textSecondary
        }

        // What is being opened: "Opening “report.pdf” in Okular…", with a turning arc
        Row {
            id: openingRow

            readonly property bool shown: status.explorer.openingText.length > 0
            // The last text stays while the row fades out
            property string lastText: ""

            Connections {
                target: status.explorer

                function onOpeningTextChanged() {
                    if (status.explorer.openingText.length > 0)
                        openingRow.lastText = status.explorer.openingText
                }
            }

            anchors.verticalCenter: parent.verticalCenter
            spacing: Theme.spacingS
            visible: shown || opacity > 0
            opacity: shown ? 1 : 0

            Behavior on opacity { NumberAnimation { duration: Theme.durationFast } }

            Rectangle {
                anchors.verticalCenter: parent.verticalCenter
                width: 1
                height: 12
                color: Theme.divider
                visible: selectionLabel.visible || status.tab && status.tab.isFolder
            }

            ProgressRing {
                anchors.verticalCenter: parent.verticalCenter
                width: 12
                height: 12
                thickness: 2
                value: 0.3

                // A NumberAnimation: an Animator would drop a frame at its start
                NumberAnimation on rotation {
                    running: openingRow.visible
                    from: 0
                    to: 360
                    duration: 900
                    loops: Animation.Infinite
                }
            }

            LText {
                anchors.verticalCenter: parent.verticalCenter
                width: Math.min(implicitWidth, 360)
                text: openingRow.lastText
                elide: Text.ElideMiddle
                font.pixelSize: Theme.fontCaption
                color: Theme.textSecondary
            }
        }
    }

    // Progress of the jobs: the oldest one that runs
    Row {
        id: jobRow

        readonly property var job: Files.jobs.length > 0 ? Files.jobs[0] : null
        readonly property int more: Files.jobs.length - 1

        anchors.centerIn: parent
        spacing: Theme.spacingS
        visible: job !== null

        LText {
            anchors.verticalCenter: parent.verticalCenter
            width: Math.min(implicitWidth, 300)
            text: {
                const job = jobRow.job
                if (!job)
                    return ""
                const what = job.kind === FileJob.Move ? qsTr("Moving")
                           : job.kind === FileJob.Trash ? qsTr("Moving to the Recycle Bin")
                           : job.kind === FileJob.Restore ? qsTr("Restoring")
                           : job.kind === FileJob.Purge || job.kind === FileJob.EmptyTrash ? qsTr("Deleting")
                           : qsTr("Copying")
                const items = job.totalItems > 1 ? " " + qsTr("%1 of %2").arg(Math.min(job.doneItems + 1, job.totalItems)).arg(job.totalItems) : ""
                const current = job.current.length > 0 ? " · " + job.current : ""
                return what + items + current
            }
            font.pixelSize: Theme.fontCaption
            color: Theme.textSecondary
        }

        Rectangle {
            anchors.verticalCenter: parent.verticalCenter
            width: 160
            height: 4
            radius: 2
            color: Theme.controlStrong
            clip: true

            Rectangle {
                width: jobRow.job && jobRow.job.progress >= 0 ? parent.width * jobRow.job.progress : parent.width / 4
                height: parent.height
                radius: 2
                color: Theme.accent

                Behavior on width { NumberAnimation { duration: 100 } }
            }
        }

        LText {
            anchors.verticalCenter: parent.verticalCenter
            visible: jobRow.job !== null && jobRow.job.progress >= 0
            text: jobRow.job ? Math.round(Math.max(0, jobRow.job.progress) * 100) + "%" : ""
            font.pixelSize: Theme.fontCaption
            color: Theme.textSecondary
        }

        LText {
            anchors.verticalCenter: parent.verticalCenter
            visible: jobRow.more > 0
            text: qsTr("+%1 more").arg(jobRow.more)
            font.pixelSize: Theme.fontCaption
            color: Theme.textTertiary
        }

        ExplorerButton {
            anchors.verticalCenter: parent.verticalCenter
            implicitWidth: 22
            implicitHeight: 22
            iconName: "window-close-symbolic"
            iconSize: 10
            toolTip: qsTr("Cancel")
            onClicked: if (jobRow.job) jobRow.job.cancel()
        }
    }

    Row {
        anchors.right: parent.right
        anchors.rightMargin: Theme.spacingS
        anchors.verticalCenter: parent.verticalCenter
        spacing: 2

        ExplorerButton {
            implicitWidth: 26
            implicitHeight: 24
            iconName: "view-list-details-symbolic"
            iconSize: 14
            toolTip: qsTr("Details")
            highlighted: status.tab && status.tab.viewMode === "details"
            onClicked: status.explorer.setView("details")
        }
        ExplorerButton {
            implicitWidth: 26
            implicitHeight: 24
            iconName: "view-list-icons-symbolic"
            iconSize: 14
            toolTip: qsTr("Large icons")
            highlighted: status.tab && status.tab.viewMode !== "details"
            onClicked: status.explorer.setView("large")
        }
    }
}
