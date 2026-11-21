import QtQuick
import QtQuick.Controls
import QtQuick.Layouts
import QtQuick.Effects
ApplicationWindow {
    id: window
    visible: true
    width: 1000
    height: 720
    minimumWidth: 560
    minimumHeight: 420
    title: "SuperFeed"
    property var barState: false
    property var articleBar: []
    readonly property int sidebarWidth: Math.max(170, Math.min(260, width * 0.25))
    ColumnLayout {
        anchors.fill: parent
        spacing: 0
        RowLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            spacing: 0
            Rectangle {
                id: sidebar
                Layout.preferredWidth: window.sidebarWidth
                Layout.minimumWidth: 150
                Layout.fillHeight: true
                color: palette.window
                border.width: 2
                border.color: palette.base
                ColumnLayout {
                    anchors.topMargin: window.width < 700 ? 10 : 16
                    anchors.leftMargin: window.width < 700 ? 10 : 16
                    anchors.rightMargin: window.width < 700 ? 10 : 16
                    anchors.fill: parent
                    spacing: 10
                    RowLayout {
                        Layout.fillHeight: true
                        Layout.fillWidth: true
                        spacing: 2
                        Label {
                            text: "SuperFeed"
                            font.pixelSize: 21
                            font.bold: true
                            Layout.fillWidth: true
                            elide: Text.ElideRight
                        }
                        ToolButton {
                            ToolTip.text: "Adicionar categoria"
                            ToolTip.visible: hovered
                            onClicked: addCategory.open()

                            contentItem: SvgIcon {
                                svgName: "add_category.svg"
                                primaryColor: palette.text
                                secondaryColor: "transparent"
                                width: parent.width
                                height: parent.height
                            }
                        }
                        ToolButton {
                            ToolTip.text: "Adicionar feed"
                            ToolTip.visible: hovered
                            onClicked: {
                                addFeedDialog.categoryId = 1
                                addFeedDialog.open()
                            }
                            contentItem: SvgIcon {
                                svgName: "add_feed.svg"
                                primaryColor: palette.text
                                secondaryColor: "transparent"
                                width: parent.width
                                height: parent.height
                            }
                        }
                        ToolButton {
                            ToolTip.text: "Atualizar feeds"
                            ToolTip.visible: hovered
                            onClicked: reader.refreshAll()
                            contentItem: SvgIcon {
                                svgName: "update.svg"
                                primaryColor: palette.text
                                secondaryColor: "transparent"
                                width: parent.width
                                height: parent.height
                            }
                        }
                    }
                    ListView {
                        id: fixedCategory
                        Layout.fillWidth: true
                        Layout.preferredHeight: modelSchema.length * 38
                        interactive: false
                        property var modelSchema: [
                            { label: "Todos os artigos", mode: "all" },
                            { label: "Favoritos", mode: "starred" }
                        ]
                        model: modelSchema
                        delegate: Rectangle {
                            required property var modelData
                            required property int index
                            width: fixedCategory.width
                            height: 38
                            radius: 7
                            color: categoriesList.selectedCategory === -1 && categoriesList.selectedFeed === index
                                ? palette.highlight
                                : fixedMouse.containsMouse ? palette.base : "transparent"
                            RowLayout {
                                anchors.fill: parent
                                anchors.leftMargin: 12
                                anchors.rightMargin: 8
                                Label {
                                    text: modelData.label
                                    Layout.fillWidth: true
                                    elide: Text.ElideRight
                                    color: palette.text
                                }
                            }
                            MouseArea {
                                id: fixedMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                onClicked: {
                                    categoriesList.selectedCategory = -1
                                    categoriesList.selectedFeed = index
                                    articlesGrid.articleSelected = -1
                                    switch (modelData.mode) {
                                        case "all":
                                            Articles.updateArticles(1, 1)
                                            break
                                        case "starred":
                                            Articles.updateArticles("articles.starred", 1)
                                            break
                                    }
                                }
                            }
                        }
                    }
                    Label {
                        text: "FEEDS"
                        font.pixelSize: 11
                        font.bold: true
                        font.letterSpacing: 1
                        opacity: 0.65
                        topPadding: 4
                    }
                    ListView {
                        id: categoriesList
                        Layout.fillWidth: true
                        Layout.fillHeight: true
                        clip: true
                        model: FeedLabels
                        property int selectedCategory: -1
                        property int selectedFeed: 0
                        property int itemHeight: 38
                        delegate: Column {
                            width: categoriesList.width
                            property int categoryIndex: index
                            property bool aberto: true
                            Button {
                                width: parent.width
                                height: 36
                                flat: true
                                text: (categoryLabel || "") + (parent.aberto ? "   ▾" : "   ▸")
                                contentItem: Text {
                                    text: parent.text
                                    color: palette.text
                                    font.bold: true
                                    elide: Text.ElideRight
                                    verticalAlignment: Text.AlignVCenter
                                    horizontalAlignment: Text.AlignLeft
                                    leftPadding: 8
                                }
                                background: Rectangle {
                                    radius: 6
                                    color: parent.hovered ? palette.mid : "transparent"
                                }
                                onClicked: parent.aberto = !parent.aberto
                            }
                            ListView {
                                id: feedsList
                                width: parent.width
                                height: parent.aberto ? contentHeight : 0
                                interactive: false
                                clip: true
                                model: feeds
                                delegate: Rectangle {
                                    required property int index
                                    required property string icon_url
                                    required property string feedlabel
                                    required property int unread
                                    required property var feedId
                                    width: feedsList.width
                                    height: categoriesList.itemHeight
                                    radius: 7
                                    color: categoriesList.selectedCategory === feedsList.parent.categoryIndex && categoriesList.selectedFeed === index
                                        ? palette.highlight
                                        : feedMouse.containsMouse ? palette.base : "transparent"
                                    RowLayout {
                                        anchors.fill: parent
                                        anchors.leftMargin: 10
                                        anchors.rightMargin: 8
                                        spacing: 9
                                        Item {
                                            Layout.preferredHeight: 16
                                            Layout.preferredWidth: 16
                                            Layout.leftMargin: 8
                                            Image {
                                                id: img
                                                anchors.fill: parent
                                                source: icon_url
                                                fillMode: Image.PreserveAspectCrop
                                                visible: false
                                            }
                                            Item {
                                                id: mask
                                                anchors.fill: parent
                                                layer.enabled: true
                                                layer.samples: 16
                                                visible: false

                                                Rectangle {
                                                    anchors.fill: parent
                                                    radius: width / 2
                                                    color: "white"
                                                }
                                            }
                                            MultiEffect {
                                                anchors.fill: img
                                                source: img
                                                maskEnabled: true
                                                maskSource: mask

                                                maskThresholdMin: 0.5
                                                maskSpreadAtMin: 1.0
                                            }
                                        }
                                        Label {
                                            Layout.fillWidth: true
                                            text: feedlabel + (unread > 0 ? " (" + unread + ")" : "")
                                            color: palette.text
                                            elide: Text.ElideRight
                                            font.pixelSize: 13
                                        }
                                    }
                                    MouseArea {
                                        id: feedMouse
                                        anchors.fill: parent
                                        hoverEnabled: true
                                        onClicked: {
                                            categoriesList.selectedCategory = feedsList.parent.categoryIndex
                                            categoriesList.selectedFeed = index
                                            articlesGrid.articleSelected = -1
                                            Articles.updateArticles("articles.feed_id", `${feedId}`)
                                        }
                                    }
                                }
                                Behavior on height {
                                    NumberAnimation { duration: 180; easing.type: Easing.OutCubic }
                                }
                            }
                        }
                    }
                }
            }
            Rectangle {
                id: articlesPanel
                Layout.fillWidth: true
                Layout.fillHeight: true
                color: palette.base
                GridView {
                    anchors.topMargin: window.width < 700 ? 10 : 16
                    anchors.rightMargin: window.width < 700 ? 10 : 16
                    anchors.leftMargin: window.width < 700 ? 10 : 16
                    id: articlesGrid
                    anchors.fill: parent
                    clip: true
                    model: Articles
                    property int articleSelected: -1
                    property int columns: Math.max(1, Math.floor(width / 245))
                    cellWidth: width / columns
                    cellHeight: Math.max(270, Math.min(330, cellWidth * 0.92))
                    ScrollBar.vertical: ScrollBar { policy: ScrollBar.AsNeeded }
                    delegate: Rectangle {
                        id: articleDelegate
                        required property string title
                        required property string summary
                        required property string author
                        required property string published_at
                        required property string article_id
                        required property var thumb_path
                        required property var icon_url
                        required property int read
                        required property int index
                        required property int starred
                        required property string url
                        width: articlesGrid.cellWidth - 10
                        height: articlesGrid.cellHeight - 10
                        radius: 10
                        color: articlesGrid.articleSelected === index
                            ? palette.highlight
                            : articleMouse.containsMouse ? palette.window : "transparent"
                        border.width: articlesGrid.articleSelected === index ? 1 : 0
                        border.color: palette.highlight
                        Column {
                            id: articleContent
                            anchors.fill: parent
                            anchors.margins: 12
                            spacing: 8
                            Item {
                                width: parent.width
                                height: width * 0.5625
                                Image {
                                    id: thumbnail
                                    anchors.fill: parent
                                    source: thumb_path ? thumb_path : icon_url
                                    fillMode: thumb_path ? Image.PreserveAspectCrop : Image.PreserveAspectFit
                                    asynchronous: true
                                    cache: true
                                    visible: false
                                }
                                Item {
                                    id: thumbnailMask
                                    anchors.fill: parent
                                    layer.enabled: true
                                    visible: false
                                    Rectangle {
                                        anchors.fill: parent
                                        radius: 8
                                        color: "white"
                                    }
                                }
                                MultiEffect {
                                    anchors.fill: thumbnail
                                    source: thumbnail
                                    maskEnabled: true
                                    maskSource: thumbnailMask
                                }
                            }
                            Label {
                                width: parent.width
                                text: articleDelegate.title
                                color: palette.text
                                font.pixelSize: window.width < 700 ? 14 : 16
                                font.bold: articleDelegate.read === 0
                                wrapMode: Text.Wrap
                                maximumLineCount: 3
                                elide: Text.ElideRight
                            }
                            Label {
                                width: parent.width
                                text: articleDelegate.author + " · " + articleDelegate.published_at
                                color: palette.placeholderText
                                font.pixelSize: 11
                                elide: Text.ElideRight
                            }
                            Item { Layout.fillHeight: true }
                        }
                        MouseArea {
                            id: articleMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            acceptedButtons: Qt.LeftButton | Qt.RightButton
                            onClicked: function(mouse) {
                                if (mouse.button === Qt.LeftButton) {
                                    if (barState === article_id) {
                                        barState = false
                                    } else {
                                        barState = article_id
                                        articleBar = [icon_url, title]
                                    }
                                } else if (mouse.button === Qt.RightButton) {
                                    articleMenu.popup(mouse.x, mouse.y)
                                }
                            }
                        }
                        Menu {
                            id: articleMenu
                            padding: 5
                            popupType: Popup.Item
                            Action {
                                text: articleDelegate.read === 0 ? "Marcar como lido" : "Marcar como não lido"
                                onTriggered: Articles.setRead(articleDelegate.article_id, articleDelegate.read === 0)
                            }
                            Action {
                                text: articleDelegate.starred === 0 ? "Adicionar aos favoritos" : "Remover dos favoritos"
                                onTriggered: Articles.setStarred(articleDelegate.article_id, articleDelegate.starred === 0)
                            }
                            Action {
                                text: "Copiar link"
                                onTriggered: Articles.copyLink(articleDelegate.url)
                            }
                            delegate: MenuItem {
                                id: menuItem
                                contentItem: Text {
                                    text: menuItem.text
                                    color: palette.text
                                    verticalAlignment: Text.AlignVCenter
                                    leftPadding: 10
                                }
                                background: Rectangle {
                                    radius: 5
                                    color: menuItem.highlighted ? palette.highlight : palette.window
                                }
                            }
                            background: Rectangle {
                                implicitWidth: 210
                                radius: 8
                                color: palette.window
                                border.color: palette.mid
                                border.width: 1
                            }
                        }
                    }
                }
            }
        }
        Rectangle {
            Layout.fillWidth: true
            Layout.preferredHeight: 48
            color: palette.window
            RowLayout{
                spacing: 0
                anchors.fill: parent
                RowLayout {
                    Layout.preferredWidth: sidebar.width
                }
                RowLayout{
                    Layout.fillHeight: true
                    Layout.preferredWidth: window.width -sidebar.width
                    Item {
                        Layout.fillHeight: true
                        Layout.preferredWidth: height
                        Layout.margins: 4
                        Image {
                            id: img
                            anchors.fill: parent
                            source: articleBar[0]
                            fillMode: Image.PreserveAspectCrop
                            visible: false
                        }
                        Item {
                            id: mask
                            anchors.fill: parent
                            layer.enabled: true
                            layer.samples: 16
                            visible: false

                            Rectangle {
                                anchors.fill: parent
                                radius: width / 2
                                color: "white"
                            }
                        }
                        MultiEffect {
                            anchors.fill: img
                            source: img
                            maskEnabled: true
                            maskSource: mask

                            maskThresholdMin: 0.5
                            maskSpreadAtMin: 1.0
                        }
                    }
                    Label {
                        Layout.fillWidth: true
                        Layout.margins: 4
                        text: articleBar[1]
                        color: palette.text
                        font.pixelSize: window.width < 700 ? 14 : 16
                        font.bold: articleDelegate.read === 0
                        wrapMode: Text.Wrap
                        maximumLineCount: 1
                        elide: Text.ElideRight
                    }
                    SvgIcon {
                        svgName: "star.svg"
                        secondaryColor: palette.text
                        isNone:1
                    }
                    SvgIcon {
                        svgName: "completed.svg"
                        primaryColor: palette.text
                        secondaryColor: "transparent"
                    }
                    SvgIcon {
                        svgName: "copy_link.svg"
                        primaryColor: palette.text
                        secondaryColor: "transparent"
                    }
                    SvgIcon {
                        svgName: "open_link.svg"
                        primaryColor: palette.text
                        secondaryColor: "transparent"
                    }
                }
            }
        }
    }
}