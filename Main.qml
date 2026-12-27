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
    property bool readFilter: false
    property bool noreadFilter: false
    property bool starredFilter: false
    property string pendingFeedId: ""
    property string renameTargetType: ""
    property string renameTargetId: ""
    property string deleteTargetType: ""
    property string deleteTargetId: ""
    function promptRename(type, id, label) {
        renameTargetType = type
        renameTargetId = id
        renameName.text = label
        renameDialog.open()
        renameName.forceActiveFocus()
        renameName.selectAll()
    }
    function promptDelete(type, id, label) {
        deleteTargetType = type
        deleteTargetId = id
        deleteMessage.text = `Excluir ${type === "category" ? "a categoria" : "o feed"} “${label}”?`
        deleteDialog.open()
    }
    property var udfunc: [1, 1, [readFilter,noreadFilter,starredFilter]]
    function updateArticlesQML(...parm) {
        let newerParm = [...udfunc]
        for (let i = 0; i < parm.length; i++) {
            if (parm[i] !== "manter") {
                newerParm[i] = parm[i]
            }
        }
        udfunc = newerParm
        Articles.updateArticles(...udfunc)
    }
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
                            onClicked: categoryDialog.open()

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
                            onClicked: feedDialog.open()
                            contentItem: SvgIcon {
                                svgName: "add_feed.svg"
                                primaryColor: palette.text
                                secondaryColor: "transparent"
                                width: parent.width
                                height: parent.height
                            }
                        }
                        ToolButton {
                            ToolTip.text: "Adicionar Video Único"
                            ToolTip.visible: hovered
                            onClicked: youtubeVideoDialog.open()
                            contentItem: SvgIcon {
                                svgName: "youtube.svg"
                                primaryColor: palette.text
                                secondaryColor: "transparent"
                                width: parent.width
                                height: parent.height
                            }
                        }
                        ToolButton {
                            property string svgNow: "update.svg"
                            ToolTip.text: "Atualizar feeds"
                            ToolTip.visible: hovered
                            Timer {
                                id: updateTimer
                                interval: 600
                                repeat: false
                                onTriggered: {
                                    const error = FeedLabels.refreshAll()
                                    if (error) { operationError.message = error; operationError.open() }
                                    parent.svgNow = "update.svg"
                                    operationError.close()
                                }
                            }
                            onClicked: {
                                operationError.message = "Atualiznado feeds, aguarde..."
                                operationError.open()
                                svgNow = "update-loading.svg"
                                Qt.callLater(() => {
                                    updateTimer.start()
                                })
                            }
                            contentItem: SvgIcon {
                                svgName: parent.svgNow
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
                                    text: modelData.mode === "all" && FeedLabels.totalUnread > 0
                                        ? modelData.label + " (" + FeedLabels.totalUnread + ")"
                                        : modelData.label
                                    Layout.fillWidth: true
                                    elide: Text.ElideRight
                                    color: palette.text
                                }
                            }
                            MouseArea {
                                id: fixedMouse
                                anchors.fill: parent
                                hoverEnabled: true
                                acceptedButtons: Qt.LeftButton | Qt.RightButton
                                onClicked: function(mouse) {
                                    if (mouse.button === Qt.LeftButton) {
                                        categoriesList.selectedCategory = -1
                                        categoriesList.selectedFeed = index
                                        articlesGrid.articleSelected = -1
                                        barState = false
                                        switch (modelData.mode) {
                                            case "all":
                                                updateArticlesQML(1, 1, "manter")
                                                break
                                            case "starred":
                                                updateArticlesQML("articles.starred", 1, "manter")
                                                break
                                        }
                                    } else if (mouse.button === Qt.RightButton) {
                                        dFeedMenu.popup(mouse.x, mouse.y)
                                    }
                                }
                            }
                            Menu {
                                id: dFeedMenu
                                padding: 5
                                popupType: Popup.Item
                                Action {
                                    text: "Marcar todos os artigos como lido"
                                    onTriggered: {
                                        Articles.markAllRead()
                                        updateArticlesQML("manter","manter","manter")
                                    }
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
                                        color: menuItem.highlighted ? palette.highlight : palette.base
                                    }
                                }
                                background: Rectangle {
                                    implicitWidth: 210
                                    radius: 8
                                    color: palette.base
                                    border.color: palette.mid
                                    border.width: 1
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
                            id: categorySpace
                            width: categoriesList.width
                            property int categoryIndex: index
                            property bool aberto: categoryOpened==1? true : false
                            Rectangle {
                                width: parent.width
                                height: 36
                                radius: 6
                                color: categoriesList.selectedCategory == categoryIndex? 
                                    categoriesList.selectedFeed == -1? palette.highlight : palette.mid 
                                    : 
                                    categoryMouse.containsMouse ? palette.mid : "transparent"
                                RowLayout {
                                    Layout.alignment: Qt.AlignLeft
                                    anchors.fill: parent
                                    spacing: 3
                                    Text {
                                        Layout.leftMargin: 8
                                        text: (categoryLabel || "") + (categoryUnread > 0 ? " (" + categoryUnread + ")" : "")
                                        color: palette.text
                                        font.bold: true
                                        elide: Text.ElideRight
                                    }
                                    ToolButton {
                                        contentItem: Text {
                                            text: (categorySpace.aberto ? "   ▾" : "   ▸")
                                            color: palette.text
                                            font.bold: true
                                            elide: Text.ElideRight
                                            verticalAlignment: Text.AlignVCenter
                                            horizontalAlignment: Text.AlignLeft
                                        }
                                        onClicked: {
                                            categorySpace.aberto = !categorySpace.aberto
                                            FeedLabels.setOpened(categorySpace.aberto,categoryId)
                                        }
                                    }
                                    Item {
                                        Layout.fillWidth: true
                                    }
                                }
                                MouseArea {
                                    id: categoryMouse
                                    anchors.fill: parent
                                    z: -1
                                    hoverEnabled: true
                                    acceptedButtons: Qt.LeftButton | Qt.RightButton
                                    onClicked: function(mouse) {
                                        if (mouse.button === Qt.LeftButton) {
                                            categoriesList.selectedCategory = categoryIndex
                                            categoriesList.selectedFeed = -1
                                            updateArticlesQML("category_id", categoryId, "manter")
                                        } else if (categoryId !== "") {
                                            categoryContext.popup(mouse.x, mouse.y)
                                        }
                                    }
                                }
                            }
                            Menu {
                                id: categoryContext
                                Action {
                                    text: "Marcar como lido"
                                    onTriggered: Articles.markCategoryRead(categoryId)
                                }
                                Action {
                                    text: "Editar nome"
                                    onTriggered: window.promptRename("category", categoryId, categoryLabel)
                                }
                                Action {
                                    text: "Excluir categoria"
                                    onTriggered: window.promptDelete("category", categoryId, categoryLabel)
                                }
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
                                        acceptedButtons: Qt.LeftButton | Qt.RightButton
                                        onClicked: function(mouse) {
                                            if (mouse.button === Qt.RightButton) {
                                                feedContext.popup(mouse.x, mouse.y)
                                                return
                                            }
                                            categoriesList.selectedCategory = feedsList.parent.categoryIndex
                                            categoriesList.selectedFeed = index
                                            articlesGrid.articleSelected = -1
                                            barState = false
                                            updateArticlesQML("articles.feed_id", `${feedId}`, "manter")
                                        }
                                    }
                                    Menu {
                                        id: feedContext
                                        Action {
                                            text: "Marcar todos os artigos como lido"
                                            onTriggered: {
                                                Articles.markFeedRead(feedId)
                                                updateArticlesQML("manter","manter","manter")
                                            }
                                        }
                                        Action { 
                                            text: "Editar nome"
                                            onTriggered: window.promptRename("feed", feedId, feedlabel) 
                                        }
                                        Action {
                                            text: "Mudar categoria"
                                            onTriggered: {
                                                feedCategoryTarget = feedId
                                                feedCategoryChoice = categoryId
                                                feedCategoryDialog.open()
                                            }
                                        }
                                        Action {
                                            text: "Excluir feed"
                                            onTriggered: window.promptDelete("feed", feedId, feedlabel) 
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
                    id: articlesGrid
                    anchors.topMargin: window.width < 700 ? 10 : 16
                    anchors.leftMargin: window.width < 700 ? 10 : 16
                    anchors.fill: parent
                    clip: true
                    model: Articles
                    property int articleSelected: -1
                    property int columns: Math.max(1, Math.floor(width / 245))
                    cellWidth: width / columns
                    cellHeight: Math.max(270, Math.min(330, cellWidth * 0.92))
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
                        required property string feed_id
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
                                        articlesGrid.articleSelected = -1
                                    } else {
                                        barState = article_id
                                        articleBar = [icon_url, title, url, article_id, read, starred, feed_id]
                                        articlesGrid.articleSelected = index
                                    }
                                } else if (mouse.button === Qt.RightButton) {
                                    articleMenu.popup(mouse.x, mouse.y)
                                    barState = article_id
                                    articleBar = [icon_url, title, url, article_id, read, starred, feed_id]
                                    articlesGrid.articleSelected = index
                                }
                            }
                        }
                        Menu {
                            id: articleMenu
                            padding: 5
                            popupType: Popup.Item
                            Action {
                                text: "Abrir no navegador"
                                onTriggered: {
                                    Qt.openUrlExternally(articleDelegate.url)
                                    Articles.setRead(articleDelegate.article_id, 1)
                                    articleDelegate.read = 1
                                }
                            }
                            Action {
                                text: articleDelegate.read === 0 ? "Marcar como lido" : "Marcar como não lido"
                                onTriggered: {
                                    Articles.setRead(articleDelegate.article_id, articleDelegate.read === 0)
                                }
                            }
                            Action {
                                text: articleDelegate.starred === 0 ? "Adicionar aos favoritos" : "Remover dos favoritos"
                                onTriggered: {
                                    Articles.setStarred(articleDelegate.article_id, articleDelegate.starred === 0)
                                }
                            }
                            Action {
                                text: "Copiar link"
                                onTriggered: {
                                    Articles.copyLink(articleDelegate.url)
                                }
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
                    SvgIcon {
                        id: readOnly
                        Layout.fillHeight: true
                        Layout.preferredWidth: height
                        Layout.margins: 4
                        Layout.alignment: Qt.AlignCenter
                        imgMargins: 6
                        svgName: "read.svg"
                        primaryColor: palette.text
                        secondaryColor: "transparent"
                        bgColor: readFilter ? palette.highlight : readOnlyMouse.containsMouse? palette.base : palette.window
                        ToolTip {
                            visible: readOnlyMouse.containsMouse
                            text: "Filtrar somente os lidos"
                            delay: 500
                        }
                        MouseArea {
                            id: readOnlyMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                readFilter = !readFilter
                                noreadFilter = false
                                updateArticlesQML("manter","manter", [noreadFilter,readFilter,starredFilter])
                            }
                        }
                    }
                    SvgIcon {
                        id: noreadOnly
                        Layout.fillHeight: true
                        Layout.preferredWidth: height
                        Layout.margins: 4
                        Layout.alignment: Qt.AlignCenter
                        imgMargins: 6
                        svgName: "noread.svg"
                        primaryColor: palette.text
                        secondaryColor: "transparent"
                        bgColor: noreadFilter ? palette.highlight : noreadOnlyMouse.containsMouse? palette.base : palette.window
                        ToolTip {
                            visible: noreadOnlyMouse.containsMouse
                            text: "Filtrar somente os não lidos"
                            delay: 500
                        }
                        MouseArea {
                            id: noreadOnlyMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                noreadFilter = !noreadFilter
                                readFilter = false
                                updateArticlesQML("manter","manter", [noreadFilter,readFilter,starredFilter])
                            }
                        }
                    }
                    SvgIcon {
                        id: starredOnly
                        Layout.fillHeight: true
                        Layout.preferredWidth: height
                        Layout.margins: 4
                        Layout.alignment: Qt.AlignCenter
                        imgMargins: 6
                        svgName: "star.svg"
                        primaryColor: palette.text
                        secondaryColor: palette.text
                        bgColor: starredFilter ? palette.highlight : starredOnlyMouse.containsMouse? palette.base : palette.window
                        ToolTip {
                            visible: starredOnlyMouse.containsMouse
                            text: "Filtrar somente os favoritos"
                            delay: 500
                        }
                        MouseArea {
                            id: starredOnlyMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                starredFilter = !starredFilter
                                updateArticlesQML("manter","manter", [noreadFilter,readFilter,starredFilter])
                            }
                        }
                    }
                    SvgIcon {
                        id: clearFilter
                        Layout.fillHeight: true
                        Layout.preferredWidth: height
                        Layout.margins: 4
                        Layout.alignment: Qt.AlignCenter
                        imgMargins: 6
                        svgName: "clear_filter.svg"
                        primaryColor: palette.text
                        secondaryColor: "transparent"
                        bgColor: clearFilterMouse.containsMouse? palette.base : palette.window
                        ToolTip {
                            visible: clearFilterMouse.containsMouse
                            text: "Limpar filtros"
                            delay: 500
                        }
                        MouseArea {
                            id: clearFilterMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                noreadFilter = false
                                readFilter = false
                                starredFilter = false
                                updateArticlesQML("manter","manter", [noreadFilter,readFilter,starredFilter])
                            }
                        }
                    }
                }
                RowLayout{
                    Layout.fillHeight: true
                    Layout.preferredWidth: window.width -sidebar.width
                    Item {
                        Layout.fillHeight: true
                        Layout.preferredWidth: height
                        Layout.margins: 4
                        visible: barState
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
                        font.bold: articleBar[4]==0
                        wrapMode: Text.Wrap
                        maximumLineCount: 1
                        elide: Text.ElideRight
                        visible: barState
                    }
                    SvgIcon {
                        id: starred
                        Layout.fillHeight: true
                        Layout.preferredWidth: height
                        Layout.margins: 4
                        imgMargins: 6
                        svgName: "star.svg"
                        primaryColor: palette.text
                        secondaryColor: palette.text
                        isNone: articleBar[5]==0? 1 : 2
                        visible: barState
                        bgColor: starredMouse.containsMouse ? palette.base : "transparent"
                        ToolTip {
                            visible: starredMouse.containsMouse
                            text: articleBar[5]==0? "Marcar como favorito" : "Desmarcar favorito"
                            delay: 500
                        }
                        MouseArea {
                            id: starredMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                let newState = articleBar[5] === 1 ? 0 : 1
                                Articles.setStarred(articleBar[3], newState)
                                let updated = articleBar.slice()
                                updated[5] = newState
                                articleBar = updated
                            }
                        }
                    }
                    SvgIcon {
                        id: read
                        Layout.fillHeight: true
                        Layout.preferredWidth: height
                        Layout.margins: 4
                        imgMargins: 6
                        svgName: articleBar[4]==0? "read.svg" : "noread.svg"
                        primaryColor: palette.text
                        secondaryColor: "transparent"
                        visible: barState
                        bgColor: readMouse.containsMouse ? palette.base : "transparent"
                        ToolTip {
                            visible: readMouse.containsMouse
                            text: articleBar[4]==0? "Marcar como lido" : "Marcar como não lido"
                            delay: 500
                        }
                        MouseArea {
                            id: readMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                let newState = articleBar[4] === 1 ? 0 : 1
                                Articles.setRead(articleBar[3], newState)
                                let updated = articleBar.slice()
                                updated[4] = newState
                                articleBar = updated
                            }
                        }
                    }
                    SvgIcon {
                        id: copyLink
                        property bool temporaryIcon: false
                        Layout.fillHeight: true
                        Layout.preferredWidth: height
                        Layout.margins: 4
                        imgMargins: 6
                        svgName: temporaryIcon? "completed.svg" : "copy_link.svg"
                        primaryColor: palette.text
                        secondaryColor: "transparent"
                        visible: barState
                        bgColor: copyLinkMouse.containsMouse ? palette.base : "transparent"
                        ToolTip {
                            visible: copyLinkMouse.containsMouse
                            text: "Copiar link do artigo"
                            delay: 500
                        }
                        MouseArea {
                            id: copyLinkMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                Articles.copyLink(articleBar[2])
                                copyLink.temporaryIcon = true
                                resetTimer.restart()
                            }
                        }
                        Timer {
                            id: resetTimer
                            interval: 1500
                            repeat: false
                            onTriggered: copyLink.temporaryIcon = false
                        }
                    }
                    SvgIcon {
                        id: openLink
                        Layout.fillHeight: true
                        Layout.preferredWidth: height
                        Layout.margins: 4
                        imgMargins: 6
                        svgName: "open_link.svg"
                        primaryColor: palette.text
                        secondaryColor: "transparent"
                        visible: barState
                        bgColor: openLinkMouse.containsMouse ? palette.base : "transparent"
                        ToolTip {
                            visible: openLinkMouse.containsMouse
                            text: "Abrir artigo no navegador"
                            delay: 500
                        }
                        MouseArea {
                            id: openLinkMouse
                            anchors.fill: parent
                            hoverEnabled: true
                            onClicked: {
                                Qt.openUrlExternally(articleBar[2])
                                Articles.setRead(articleBar[3], 1)
                                articleBar[4] = 1
                            }
                        }
                    }
                }
            }
        }
    }
    Dialog {
        id: categoryDialog
        title: "Adicionar categoria"
        modal: true
        anchors.centerIn: parent
        width: 400
        standardButtons: Dialog.NoButton
        contentItem: ColumnLayout {
            spacing: 12
            Label {
                text: "Insira o nome da nova categoria:"
            }
            TextField {
                id: categoryName
                Layout.fillWidth: true
                placeholderText: "Notícias, Youtube, etc"
                inputMethodHints: Qt.ImhUrlCharactersOnly
                onAccepted: createCategoryButton.clicked()
            }
            RowLayout {
                Layout.fillWidth: true
                Item {
                    Layout.fillWidth: true
                }
                Button {
                    text: "Cancelar"
                    onClicked: categoryDialog.close()
                }
                Button {
                    text: "Criar"
                    id: createCategoryButton
                    highlighted: true

                    onClicked: {
                        FeedLabels.newCategory(categoryName.text)
                        categoryName.clear()
                        categoryDialog.close()
                    }
                }
            }
        }
    }
    Dialog {
        id: feedDialog
        title: "Adicionar feed"
        modal: true
        anchors.centerIn: parent
        width: 400
        standardButtons: Dialog.NoButton
        contentItem: ColumnLayout {
            spacing: 12
            Label { text: "Nome:" }
            TextField {
                id: feedLabelInput
                Layout.fillWidth: true
                placeholderText: "Nome exibido na lista"
                onAccepted: addFeedButton.clicked()
            }
            Label {
                text: "Insira o endereço do site ou canal:"
            }
            TextField {
                id: feedAddress
                Layout.fillWidth: true
                placeholderText: "exemplo.com ou youtube.com/@canalDoETI"
                inputMethodHints: Qt.ImhUrlCharactersOnly
                onAccepted: addFeedButton.clicked()
            }
            Label { text: "Categoria:" }
            ComboBox {
                id: feedCategory
                Layout.fillWidth: true
                model: FeedLabels
                textRole: "categoryLabel"
                valueRole: "categoryId"
                currentIndex: count > 0 ? 0 : -1
            }
            RowLayout {
                Layout.fillWidth: true
                Item {
                    Layout.fillWidth: true
                }
                Button {
                    text: "Cancelar"
                    onClicked: feedDialog.close()
                }
                Button {
                    text: "Adicionar"
                    id: addFeedButton
                    highlighted: true
                    Timer {
                        id: dalayTimer
                        interval: 600
                        repeat: false
                        onTriggered: {
                            const error = FeedLabels.refreshFeed(pendingFeedId)

                            if (error) {
                                operationError.message = error
                                operationError.open()
                                feedLabelInput.clear()
                            } else {
                                operationError.close()
                            }
                        }
                    }
                    onClicked: {
                        const categoryId = feedCategory.currentValue || ""
                        const result = FeedLabels.addFeed(feedAddress.text, feedLabelInput.text, categoryId)
                        if (result.error) {
                            operationError.message = result.error
                            operationError.open()
                            feedLabelInput.clear()
                        } else {
                            pendingFeedId = result.feed_id
                            operationError.message = "Atualiznado feeds, aguarde..."
                            operationError.open()
                            feedAddress.clear()
                            feedLabelInput.clear()
                            feedDialog.close()
                            Qt.callLater(() => {
                                dalayTimer.start()
                            })
                        }
                    }
                }
            }
        }
    }
    Dialog {
        id: youtubeVideoDialog
        title: "Adicionar vídeo do YouTube"
        modal: true
        anchors.centerIn: parent
        width: 420
        standardButtons: Dialog.NoButton
        contentItem: ColumnLayout {
            spacing: 12
            Label { text: "Link do vídeo:" }
            TextField {
                id: youtubeVideoAddress
                Layout.fillWidth: true
                placeholderText: "youtube.com/watch?v=... ou youtu.be/..."
                inputMethodHints: Qt.ImhUrlCharactersOnly
                onAccepted: addYoutubeVideoButton.clicked()
            }
            Label {
                id: youtubeVideoError
                Layout.fillWidth: true
                visible: text !== ""
                wrapMode: Text.Wrap
                color: "red"
                text: ""
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Button {
                    text: "Cancelar"
                    onClicked: {
                        youtubeVideoError.text = ""
                        youtubeVideoDialog.close()
                    }
                }
                Button {
                    id: addYoutubeVideoButton
                    text: "Adicionar"
                    highlighted: true
                    onClicked: {
                        youtubeVideoError.text = ""
                        const result = FeedLabels.addYoutubeVideo(youtubeVideoAddress.text)
                        if (result.error) {
                            youtubeVideoError.text = result.error
                        } else {
                            youtubeVideoAddress.clear()
                            youtubeVideoDialog.close()
                        }
                    }
                }
            }
        }
    }
    Dialog {
        id: operationError
        property alias message: operationErrorText.text
        title: "SuperFeed"
        modal: true
        anchors.centerIn: parent
        standardButtons: Dialog.NoButton
        width: 372
        Label { id: operationErrorText; padding: 16; wrapMode: Text.Wrap; width: 340 }
    }
    Dialog {
        id: renameDialog
        title: "Editar nome"
        modal: true
        anchors.centerIn: parent
        standardButtons: Dialog.NoButton
        contentItem: ColumnLayout {
            width: 340
            spacing: 12
            Label { text: "Novo nome:" }
            TextField {
                id: renameName
                Layout.fillWidth: true
                onAccepted: saveRenameButton.clicked()
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Button { text: "Cancelar"; onClicked: renameDialog.close() }
                Button {
                    id: saveRenameButton
                    text: "Salvar"
                    highlighted: true
                    onClicked: {
                        if (renameTargetType === "category") FeedLabels.renameCategory(renameTargetId, renameName.text)
                        else FeedLabels.renameFeed(renameTargetId, renameName.text)
                        renameDialog.close()
                    }
                }
            }
        }
    }
    Dialog {
        id: deleteDialog
        title: "Confirmar exclusão"
        modal: true
        anchors.centerIn: parent
        standardButtons: Dialog.NoButton
        contentItem: ColumnLayout {
            width: 340
            spacing: 12
            Label { id: deleteMessage; Layout.fillWidth: true; wrapMode: Text.Wrap }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Button { text: "Cancelar"; onClicked: deleteDialog.close() }
                Button {
                    text: "Excluir"
                    highlighted: true
                    onClicked: {
                        if (deleteTargetType === "category") FeedLabels.deleteCategory(deleteTargetId)
                        else FeedLabels.deleteFeed(deleteTargetId)
                        deleteDialog.close()
                    }
                }
            }
        }
    }
    property string feedCategoryTarget: ""
    property string feedCategoryChoice: ""
    Dialog {
        id: feedCategoryDialog
        title: "Mudar categoria do feed"
        modal: true
        anchors.centerIn: parent
        standardButtons: Dialog.NoButton
        onOpened: {
            noFeedCategory.checked = window.feedCategoryChoice === ""
            for (let i = 0; i < feedCategorySelector.count; ++i) {
                if (feedCategorySelector.valueAt(i) === window.feedCategoryChoice) {
                    feedCategorySelector.currentIndex = i
                    break
                }
            }
        }
        contentItem: ColumnLayout {
            width: 340
            spacing: 12
            Label { text: "Escolha a nova categoria:" }
            ComboBox {
                id: feedCategorySelector
                Layout.fillWidth: true
                model: FeedLabels
                textRole: "categoryLabel"
                valueRole: "categoryId"
                enabled: !noFeedCategory.checked
            }
            RowLayout {
                Layout.fillWidth: true
                CheckBox { id: noFeedCategory; text: "Sem categoria" }
                Item { Layout.fillWidth: true }
            }
            RowLayout {
                Layout.fillWidth: true
                Item { Layout.fillWidth: true }
                Button { text: "Cancelar"; onClicked: feedCategoryDialog.close() }
                Button {
                    text: "Mover"
                    highlighted: true
                    onClicked: {
                        const category = noFeedCategory.checked ? "" : (feedCategorySelector.currentValue || "")
                        FeedLabels.moveFeedToCategory(window.feedCategoryTarget, category)
                        feedCategoryDialog.close()
                    }
                }
            }
        }
    }
}
