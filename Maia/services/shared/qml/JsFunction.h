#pragma once

// JsFunction: a JavaScript function (a QML callback) that may travel through another thread and
// is called back in its engine's thread. For the QML modules of the services: their requests go
// through the connection's thread (Cap'n Proto), and the answer's callback with them.
//
// A QJSValue belongs to its engine's thread: copying or destroying one in another thread changes
// the engine's memory from there, and the engine crashes later, somewhere else (destroying a page
// of Maia Settings: QQmlData::destroyed). A JsFunction is a handle to one QJSValue that is made
// and destroyed in the engine's thread only; the handle itself may be copied and dropped anywhere.
//
//   connection->request(..., [callback = JsFunction(callback)](const QString &error) {
//       callback.call({error});            // in the engine's thread
//   });

#include <QCoreApplication>
#include <QJSValue>
#include <QThread>

#include <memory>

class JsFunction
{
public:
    JsFunction() = default;

    // In the engine's thread
    explicit JsFunction(const QJSValue &function)
        : m_holder(function.isCallable() ? std::make_shared<Holder>(function) : nullptr)
    {
    }

    bool isCallable() const { return m_holder != nullptr; }

    // In the engine's thread; an error of the function comes back as the result (isError())
    QJSValue call(const QJSValueList &arguments = {}) const
    {
        if (!m_holder)
            return {};
        Q_ASSERT(QThread::currentThread() == m_holder->thread);
        return m_holder->value->call(arguments);
    }

private:
    struct Holder {
        explicit Holder(const QJSValue &function)
            : value(new QJSValue(function))
            , thread(QThread::currentThread())
        {
        }

        // Wherever the last handle goes: the value itself goes in its thread
        ~Holder()
        {
            if (QThread::currentThread() == thread) {
                delete value;
            } else if (QCoreApplication *app = QCoreApplication::instance()) {
                QMetaObject::invokeMethod(app, [value = value] { delete value; }, Qt::QueuedConnection);
            }
            // No application any more: the engine is gone with it, the value is left
        }

        Holder(const Holder &) = delete;
        Holder &operator=(const Holder &) = delete;

        QJSValue *value;
        QThread *thread;
    };

    std::shared_ptr<Holder> m_holder;
};
